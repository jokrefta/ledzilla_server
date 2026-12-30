use std::{
    io::Read,
    sync::{
        Mutex,
        mpsc::{SyncSender, channel},
    },
};

use anyhow::Result;
use log::{debug, trace};
use rouille::{Request, Response, input::post::BufferedFile, post_input, try_or_400};
use serde_with::skip_serializing_none;
use strum::VariantNames;
use thiserror::Error;

use super::log_err_result;
use crate::{
    LedzillaServerConfig, LedzillaServerState,
    graphics_component::ComponentList,
    renderer::{Command, CommandError, ComponentCommandParams, GetMetricsCommandResult},
    upload::{self, AnimatedImageBuf, ImageBuf, UploadError, UploadManager, UploadedAsset},
};

const API_VERSION: &str = "0.8.5";

#[derive(Debug, Error)]
pub enum LedzillaApiError {
    #[error("Json parse error")]
    JsonParseFailed(#[from] rouille::input::json::JsonError),

    #[error("Post or multipart error")]
    PostError(#[from] rouille::input::post::PostError),

    #[error("Failed to extract text body")]
    TextExtractionError(String),

    #[error("Failed to handle value in multipart field {0}: {1}")]
    BadMultipartField(String, String),

    #[error("Asset upload error")]
    Upload(#[from] UploadError),

    #[error("Missing required header: {0}")]
    MissingRequiredHeader(String),

    #[error("Rendering (on/off) state is not valid for that operation.")]
    InvalidRendererState(#[from] CommandError),

    #[error("{0}")]
    _General(String),
}

#[derive(serde::Serialize)]
struct DisplayInfo {
    width: u32,
    height: u32,
    api_version: String,
    available_fonts: &'static [&'static str],
}

#[derive(serde::Serialize)]
struct FilesList<'a> {
    files: Vec<&'a str>,
}

#[skip_serializing_none]
#[derive(serde::Deserialize, serde::Serialize)]
struct ComponentState {
    components: ComponentList,
    expiration_sec: Option<u32>,
}

#[skip_serializing_none]
#[derive(serde::Deserialize, serde::Serialize)]
struct FramerateMetrics {
    pub renderer_frame_rate: f32,
    pub display_refresh_rate: Option<f32>,
}

/// Equivalent to rouille::input::json::json_input() except it extracts the message as a string
/// and logs it
fn json_input<O>(request: &Request) -> Result<O, rouille::input::json::JsonError>
where
    O: serde::de::DeserializeOwned,
{
    use rouille::input::json::JsonError;

    if let Some(header) = request.header("Content-Type") {
        if !header.starts_with("application/json") {
            return Err(JsonError::WrongContentType);
        }
    } else {
        return Err(JsonError::WrongContentType);
    }

    if let Some(mut b) = request.data() {
        let mut buf = Vec::<u8>::new();

        b.read_to_end(&mut buf).unwrap();

        const MAX_LEN_TO_LOG: usize = 300;
        let len_to_log = MAX_LEN_TO_LOG.min(buf.len());
        if let Ok(s) = str::from_utf8(&buf[..len_to_log]) {
            trace!("Parsing JSON: {}", s);
        } else {
            trace!("Could not log json (not utf-8)");
        }

        serde_json::from_slice::<O>(&buf).map_err(From::from)
    } else {
        Err(JsonError::BodyAlreadyExtracted)
    }
}

fn extract_text_body(request: &Request, ignore_content_type: bool) -> Result<String, LedzillaApiError> {
    // TODO: handle encoding ; return NotUtf8 if a non-utf8 charset is sent
    // if no encoding is specified by the client, the default is `US-ASCII` which is compatible with UTF8

    if !ignore_content_type
        && let Some(header) = request.header("Content-Type")
        && !header.starts_with("text/plain")
    {
        return Err(LedzillaApiError::TextExtractionError(
            "Bad content type - expected text/plain".to_string(),
        ));
    }

    let body = request.data().unwrap();

    let mut out = Vec::new();
    body.take(10000)
        .read_to_end(&mut out)
        .map_err(|e| LedzillaApiError::_General(format!("IO error? {}", e)))?;

    String::from_utf8(out).map_err(|_| LedzillaApiError::TextExtractionError("Not Utf-8?".to_string()))
}

fn extract_client_id_header(request: &Request) -> Result<String, LedzillaApiError> {
    request
        .header(super::CLIENT_ID_HEADER)
        .map(String::from)
        .ok_or_else(|| LedzillaApiError::MissingRequiredHeader(super::CLIENT_ID_HEADER.to_string()))
}

// ------------------------ API handlers ------------------------ //
// These are all called from the rouille worker threads. They must return a Response, or panic.
// If they panic, Rouille automatically creates a 500 response.

pub fn handle_info_get(config: &LedzillaServerConfig) -> Response {
    Response::json(&DisplayInfo {
        width: config.canvas_size.0,
        height: config.canvas_size.1,
        api_version: API_VERSION.to_string(),
        available_fonts: crate::graphics_component::Font::VARIANTS,
    })
}

pub fn handle_metrics_framerate_get(renderer: &SyncSender<Command>) -> Response {
    let (response_sender, response_receiver) = channel::<GetMetricsCommandResult>();
    trace!("sending get component state command");
    renderer.send(Command::GetMetrics { response_sender }).unwrap();

    let response_result = response_receiver.recv().unwrap();
    let response = try_or_400!(log_err_result(response_result.map_err(|e| {
        match e {
            CommandError::InvalidState(_) => LedzillaApiError::InvalidRendererState(e),
            _ => panic!("Unexpected error when getting metrics"),
        }
    })));
    trace!("got metrics response {:?}", response);
    Response::json(&FramerateMetrics {
        renderer_frame_rate: response.renderer_frame_rate,
        display_refresh_rate: response.display_refresh_rate,
    })
}

pub fn handle_hw_params_get(renderer: &SyncSender<Command>) -> Response {
    let (response_sender, response_receiver) = channel::<String>();
    trace!("sending get hw params command");
    renderer
        .send(Command::GetConfigProperties { response_sender })
        .unwrap();

    let response = response_receiver.recv().unwrap();
    trace!("got hw params response {:?}", response);
    // response is already in json format
    Response::text(response).with_unique_header("Content-Type", "application/json; charset=utf-8")
}

pub fn handle_hw_params_post(
    req: &Request,
    renderer: &SyncSender<Command>,
    server_state: &LedzillaServerState,
) -> Response {
    *server_state.last_client_id.lock().unwrap() = try_or_400!(log_err_result(extract_client_id_header(req)));

    let (response_sender, response_receiver) = channel::<Result<(), CommandError>>();
    let content = try_or_400!(log_err_result(extract_text_body(req, true)));
    renderer
        .send(Command::SetConfigProperties {
            properties: content,
            response_sender,
        })
        .unwrap();

    match response_receiver.recv().unwrap() {
        Ok(_) => Response::empty_204(),
        Err(CommandError::UserInputError(s)) => Response::text(s).with_status_code(400),
        Err(e) => panic!("Unexpected error {}", e),
    }
}

pub fn handle_state_get(renderer: &SyncSender<Command>) -> Response {
    let (response_sender, response_receiver) = channel::<ComponentCommandParams>();
    trace!("sending get component state command");
    renderer.send(Command::GetComponents { response_sender }).unwrap();

    let response = response_receiver.recv().unwrap();
    trace!("got state response {:?}", response.components);
    Response::json(&ComponentState {
        components: response.components,
        expiration_sec: response.expiration_time.map(|t| {
            let now = std::time::Instant::now();
            if now < t {
                u32::try_from((t - now).as_secs()).unwrap_or(u32::MAX)
            } else {
                0
            }
        }),
    })
}

pub fn handle_state_post(
    req: &Request,
    renderer: &SyncSender<Command>,
    server_state: &LedzillaServerState,
) -> Response {
    *server_state.last_client_id.lock().unwrap() = try_or_400!(log_err_result(extract_client_id_header(req)));

    let now = std::time::Instant::now();
    let state: ComponentState = try_or_400!(log_err_result(
        json_input(req).map_err(LedzillaApiError::JsonParseFailed)
    ));
    let (response_sender, response_receiver) = channel::<Result<(), CommandError>>();
    renderer
        .send(Command::SetComponents {
            response_sender,
            params: ComponentCommandParams {
                components: state.components,
                expiration_time: state
                    .expiration_sec
                    .map(|s| now + std::time::Duration::from_secs(s.into())),
            },
        })
        .unwrap();

    match response_receiver.recv().unwrap() {
        Ok(_) => Response::empty_204(),
        Err(CommandError::InternalServerError(s)) => panic!("Failed to set components - {}", s),
        Err(CommandError::UserInputError(s)) => Response::text(s).with_status_code(400),
        Err(e) => panic!("Unexpected error {}", e),
    }
}

pub fn handle_display_get_on_off(renderer: &SyncSender<Command>) -> Response {
    let (response_sender, response_receiver) = channel::<bool>();

    renderer
        .send(Command::GetRunningStatus { response_sender })
        .unwrap();
    Response::text(match response_receiver.recv().unwrap() {
        true => "on",
        false => "off",
    })
}

pub fn handle_display_set_on_off(
    req: &Request,
    renderer: &SyncSender<Command>,
    server_state: &LedzillaServerState,
) -> Response {
    *server_state.last_client_id.lock().unwrap() = try_or_400!(log_err_result(extract_client_id_header(req)));

    let (response_sender, response_receiver) = channel::<bool>();

    try_or_400!(log_err_result(match extract_text_body(req, false) {
        Ok(txt) if txt.trim().eq_ignore_ascii_case("off") => {
            trace!("sending display stop command");
            renderer
                .send(Command::Stop {
                    response_sender: Some(response_sender),
                })
                .unwrap();

            if !response_receiver.recv().unwrap() {
                panic!("Failed to stop display");
            }
            trace!("got display stop response");

            Ok(Response::empty_204())
        }
        Ok(txt) if txt.trim().eq_ignore_ascii_case("on") => {
            trace!("sending display start command");
            renderer.send(Command::Start { response_sender }).unwrap();

            if !response_receiver.recv().unwrap() {
                panic!("Failed to start display");
            }
            trace!("got display start response");
            Ok(Response::empty_204())
        }
        _ => Err(LedzillaApiError::_General(
            "Content must be either \"on\" or \"off\"".to_string()
        )),
    }))
}

pub fn handle_files_get(upload_manager: &Mutex<UploadManager>) -> Response {
    let upload_manager = upload_manager.lock().unwrap();
    let files = upload_manager.list_files();
    Response::json(&FilesList { files })
}

pub fn handle_files_delete_all(upload_manager: &Mutex<UploadManager>) -> Response {
    let mut upload_manager = upload_manager.lock().unwrap();
    upload_manager.clear();
    Response::empty_204()
}

fn mk_image_asset(
    width: Option<u32>,
    height: Option<u32>,
    is_animated: bool,
    resize_filter: Option<upload::ResizeFilter>,
    data: Vec<u8>,
) -> Result<UploadedAsset, LedzillaApiError> {
    let resize = if width.is_some() || height.is_some() {
        Some(upload::ResizeOptions {
            width,
            height,
            filter: resize_filter.unwrap_or(upload::ResizeFilter::Triangle),
        })
    } else {
        None
    };
    let asset = if is_animated {
        UploadedAsset::AnimatedImage(AnimatedImageBuf::from_encoded_buffer_resize(data, &resize)?)
    } else {
        UploadedAsset::Image(ImageBuf::from_encoded_buffer_resize(data, &resize)?)
    };
    Ok(asset)
}

pub fn handle_upload(
    req: &Request,
    filename: String,
    upload_manager: &Mutex<UploadManager>,
    server_state: &LedzillaServerState,
) -> Response {
    *server_state.last_client_id.lock().unwrap() = try_or_400!(log_err_result(extract_client_id_header(req)));

    let input = try_or_400!(log_err_result(
        post_input!(req, {
            width: Option<u32>,
            height: Option<u32>,
            resize_filter: Option<String>,
            // bool means something special in post_input!, so capture as a string and convert later
            animated: String,
            file: BufferedFile,
        })
        .map_err(LedzillaApiError::PostError)
    ));
    let is_animated = input.animated.trim().eq_ignore_ascii_case("true");
    let resize_filter: Option<upload::ResizeFilter> = match input.resize_filter {
        Some(s) => Some(try_or_400!(log_err_result(
            upload::resize_filter_from_str(&s).ok_or(LedzillaApiError::BadMultipartField(
                "resize_filter".to_string(),
                "Invalid filter".to_string()
            ))
        ))),
        None => None,
    };
    debug!(
        "File upload request, width={:?} height={:?} resize_filter={:?} animated='{}' ({})",
        input.width, input.height, resize_filter, input.animated, is_animated
    );

    let asset = try_or_400!(log_err_result(mk_image_asset(
        input.width,
        input.height,
        is_animated,
        resize_filter,
        input.file.data
    )));

    let mut upload_manager = upload_manager.lock().unwrap();
    match upload_manager.insert(filename, asset) {
        // Special 201 code indicates new resource created; otherwise use 204
        Some(_) => Response::empty_204(),
        None => Response::text("Created ".to_string() + req.raw_url()).with_status_code(201),
    }
}

pub fn handle_delete_file(
    req: &Request,
    name: &str,
    upload_manager: &Mutex<UploadManager>,
    server_state: &LedzillaServerState,
) -> Response {
    *server_state.last_client_id.lock().unwrap() = try_or_400!(log_err_result(extract_client_id_header(req)));

    let mut upload_manager = upload_manager.lock().unwrap();
    match upload_manager.try_delete(name) {
        Ok(_) => Response::empty_204(),
        Err(e) => {
            log::warn!("Delete failed - {}", e);
            Response::empty_404()
        }
    }
}

pub fn handle_last_modified_id_get(server_state: &LedzillaServerState) -> Response {
    Response::text(server_state.last_client_id.lock().unwrap().clone())
}
