use std::sync::{Arc, Mutex};
use std::thread;

use display::GraphicsDisplay;
use renderer::Command;
use renderer::Renderer;
use upload::UploadManager;

pub mod display;
mod graphics_component;
mod renderer;
mod server;
mod upload;

#[derive(Debug, Clone)]
pub struct LedzillaServerConfig {
    pub ip: String,
    pub port: u16,
    pub content_root: String,
    pub canvas_size: (u32, u32),
    pub fps_log_lvl: log::Level,
}

#[derive(Debug)]
pub struct LedzillaServerState {
    pub last_client_id: Mutex<String>,
}
impl Default for LedzillaServerState {
    fn default() -> Self {
        Self {
            last_client_id: Mutex::new(String::new()),
        }
    }
}

pub fn run_server<Disp>(display_config: Disp::ConfigParams, server_config: LedzillaServerConfig) -> !
where
    Disp: GraphicsDisplay + std::fmt::Debug,
    Disp::ConfigParams: Send + Clone + 'static + for<'a> serde::Deserialize<'a> + serde::Serialize,
{
    let (snd, rcv) = std::sync::mpsc::sync_channel::<Command>(2);
    let ip_port = format!("{}:{}", server_config.ip, server_config.port);

    let upload_manager = Arc::new(Mutex::new(UploadManager::new()));
    let server_state = Arc::new(LedzillaServerState::default());

    {
        let server_state_clone = Arc::clone(&server_state);
        let upload_manager_clone = Arc::clone(&upload_manager);
        let config_clone = server_config.clone();
        thread::spawn(move || {
            let mut renderer: Renderer<Disp> =
                Renderer::new(display_config, upload_manager_clone, config_clone);
            renderer.run(rcv);
        });

        let upload_manager_clone = Arc::clone(&upload_manager);
        rouille::start_server(ip_port, move |req| {
            server::handle_request(
                snd.clone(),
                req,
                // Must clone again because this closure must implement Fn,
                // i.e. must be callable many times
                Arc::clone(&upload_manager_clone),
                Arc::clone(&server_state_clone),
                &server_config,
            )
        });
    }
}
