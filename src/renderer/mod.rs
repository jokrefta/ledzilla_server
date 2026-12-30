use self::state::{State, StateWrapper};
use crate::{
    LedzillaServerConfig,
    display::GraphicsDisplay,
    graphics_component::{
        ComponentList,
        draw::{self, MovableComponentDrawer},
    },
    upload,
};

use anyhow::Result;
use log::debug;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::{collections::VecDeque, fmt::Debug};
use thiserror::Error;

mod state;

const FRAME_TIME_HISTORY_SIZE: usize = 60;

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("Internal error: {0}")]
    InternalServerError(String),
    #[error("Bad user input. {0}")]
    UserInputError(String),
    #[error("Invalid state. {0}")]
    InvalidState(String),
}

impl From<draw::DrawerCreationError> for CommandError {
    fn from(e: draw::DrawerCreationError) -> Self {
        match e {
            draw::DrawerCreationError::BadComponentSpec(s) => Self::UserInputError(s),
            draw::DrawerCreationError::_GeneralError(s) => Self::InternalServerError(s),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ComponentCommandParams {
    pub components: ComponentList,
    pub expiration_time: Option<std::time::Instant>,
}

#[derive(Debug, Clone)]
pub struct MetricInfo {
    pub renderer_frame_rate: f32,
    pub display_refresh_rate: Option<f32>,
}

pub type CommandResult = Result<(), CommandError>;
pub type GetMetricsCommandResult = Result<MetricInfo, CommandError>;

#[derive(Debug)]
pub enum Command {
    Start {
        response_sender: Sender<CommandResult>,
    },
    Stop {
        // Set to None if no response needed (used for internally-triggered stop)
        response_sender: Option<Sender<CommandResult>>,
    },
    GetRunningStatus {
        response_sender: Sender<bool>,
    },
    GetComponents {
        response_sender: Sender<ComponentCommandParams>,
    },
    SetComponents {
        params: ComponentCommandParams,
        response_sender: Sender<CommandResult>,
    },
    GetMetrics {
        response_sender: Sender<GetMetricsCommandResult>,
    },
    GetConfigProperties {
        response_sender: Sender<String>,
    },
    SetConfigProperties {
        properties: String,
        response_sender: Sender<CommandResult>,
    },
}

pub struct Renderer<Disp>
where
    Disp: GraphicsDisplay + Debug,
{
    display_config: Disp::ConfigParams,
    // Should always be valid, but is Option so we can move out of &mut self
    state: StateWrapper<Disp>,
    components: Vec<MovableComponentDrawer>,
    components_expiration: Option<std::time::Instant>,
    upload_manager: Arc<Mutex<upload::UploadManager>>,
    config: LedzillaServerConfig,
}

impl<Disp> Renderer<Disp>
where
    Disp: GraphicsDisplay + Debug,
    Disp::ConfigParams: Clone + for<'a> serde::Deserialize<'a> + serde::Serialize,
{
    pub fn new(
        display_config: Disp::ConfigParams,
        upload_manager: Arc<Mutex<upload::UploadManager>>,
        config: LedzillaServerConfig,
    ) -> Self {
        Self {
            display_config,
            state: StateWrapper::new(State::Stopped),
            components: Vec::new(),
            upload_manager,
            config,
            components_expiration: None,
        }
    }

    pub fn run(&mut self, command_receiver: Receiver<Command>) {
        loop {
            let command = self.run_until_next_command(&command_receiver);
            debug!("received {:?} in state {}", command, self.state.get_ref());
            self.handle_command(command);
            debug!("Afterwards, state is now {}", self.state.get_ref());
        }
    }

    // Run until a command is received, and return it. Since a command may cause a state transition, we
    // break from this function to handle it before re-entering in the updated state.
    fn run_until_next_command(&mut self, command_receiver: &Receiver<Command>) -> Command {
        // we want to keep doing work in a loop and do a non-blocking check
        // each iteration to see if a command has come in.

        // Note the use of update_display allows us to render without having ownership of the display.

        match self.state.get_ref() {
            State::Stopped => command_receiver.recv().unwrap(),
            State::Rendering(..) => {
                loop {
                    let mut window_stop_requested = false;
                    self.state.update_rendering_state(|rs| {
                        let new_rs = Self::render(&mut self.components, rs, self.config.fps_log_lvl);
                        if new_rs.display.received_exit_event() {
                            window_stop_requested = true;
                        }
                        new_rs
                    });

                    if window_stop_requested {
                        return Command::Stop {
                            response_sender: None,
                        };
                    }

                    if let Some(t) = self.components_expiration
                        && std::time::Instant::now() > t
                    {
                        self.components.clear();
                        self.components_expiration = None;
                    }

                    // Early return if command found
                    match command_receiver.try_recv() {
                        Ok(c) => {
                            return c;
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => (),
                        Err(_) => panic!(),
                    }
                }
            }
        }
    }

    // Handle event, updating state if necessary
    fn handle_command(&mut self, command: Command) {
        #[rustfmt::skip]
        self.state.update(|curstate| {
            match (curstate, command) {
                //__________________________________________________
                (State::Stopped, Command::Start {response_sender}) => {
                    Self::start_up(&self.display_config, response_sender)
                }
                //__________________________________________________
                (State::Stopped, Command::Stop {response_sender}) => {
                    // no-op
                    if let Some(sender) = response_sender {
                        sender.send(Ok(())).unwrap();
                    }
                    State::Stopped
                }
                //__________________________________________________
                (State::Rendering {..}, Command::Stop {response_sender}) => {
                    Self::shut_down(response_sender)
                }
                //__________________________________________________
                (state @ State::Rendering {..}, Command::Start {response_sender}) => {
                    // no-op
                    response_sender.send(Ok(())).unwrap();
                    state
                }
                //__________________________________________________
                (state, Command::GetComponents {response_sender}) => {
                    Self::get_components(&self.components, self.components_expiration, response_sender);
                    state
                }
                //__________________________________________________
                (state, Command::SetComponents {response_sender, params}) => {
                    Self::set_components(
                        &mut self.components,
                        &mut self.components_expiration,
                        params,
                        response_sender,
                        &self.upload_manager,
                        self.config.canvas_size
                    );
                    state
                }
                //__________________________________________________
                (state @ State::Rendering(..), Command::GetRunningStatus { response_sender }) => {
                    response_sender.send(true).unwrap();
                    state
                }
                //__________________________________________________
                (state @ State::Stopped, Command::GetRunningStatus { response_sender }) => {
                    response_sender.send(false).unwrap();
                    state
                }
                //__________________________________________________
                (State::Rendering(rendering_state), Command::GetMetrics {response_sender}) => {
                    Self::get_metrics(&rendering_state.recent_frame_timestamps, &rendering_state.display, response_sender);
                    State::Rendering(rendering_state)
                }
                //__________________________________________________
                (state, Command::GetMetrics {response_sender}) => {
                    response_sender.send(
                        Err(CommandError::InvalidState("Reading metrics only valid in rendering state (display 'on')".to_string()))
                    ).unwrap();
                    state
                }
                //__________________________________________________
                (state, Command::GetConfigProperties { response_sender }) => {
                    Self::get_display_config(&self.display_config, response_sender);
                    state
                }
                //__________________________________________________
                (state, Command::SetConfigProperties { response_sender, properties }) => {
                    Self::set_display_config(&mut self.display_config, properties, response_sender);
                    state
                }
                //__________________________________________________

                // No default case - we want every command to be responded to.
            }
        });
    }

    // These are implemented as associated functions rather than methods because
    // they are called from a context where self.state has already been borrowed exclusively
    // so we cannot borrow self.

    /// Create display and return next state. Send a true response on the channel.
    fn start_up(display_config: &Disp::ConfigParams, success_sender: Sender<CommandResult>) -> State<Disp> {
        match Disp::try_create(display_config.clone()) {
            Ok(display) => {
                success_sender.send(Ok(())).unwrap();
                State::Rendering(state::RenderingState {
                    display,
                    recent_frame_timestamps: VecDeque::with_capacity(FRAME_TIME_HISTORY_SIZE),
                    last_fps_log_time: std::time::Instant::now(),
                })
            }
            Err(e) => {
                success_sender
                    .send(Err(CommandError::InternalServerError(e)))
                    .unwrap();
                State::Stopped
            }
        }
    }

    /// Shut down display and return next state. Send a true response on the channel.
    fn shut_down(success_sender: Option<Sender<CommandResult>>) -> State<Disp> {
        if let Some(sender) = success_sender {
            sender.send(Ok(())).unwrap();
        }
        State::Stopped
    }

    /// Compute average FPS given timestamps for recent consecutive frames.
    /// Return Some(FPS, avg_frame_time_ms) or None if not enough data.
    fn compute_renderer_fps(timestamps: &VecDeque<std::time::Instant>) -> Option<(f32, f32)> {
        if timestamps.len() <= 1 {
            return None;
        }
        let avg_t = (*timestamps.back().unwrap() - *timestamps.front().unwrap()).as_secs_f32()
            / (timestamps.len() - 1) as f32;
        Some((1.0 / avg_t, avg_t * 1000.0))
    }

    /// Take the display, draw onto it, update it, and return it back.
    fn render(
        components: &mut Vec<MovableComponentDrawer>,
        rendering_state: state::RenderingState<Disp>,
        fps_log_lvl: log::Level,
    ) -> state::RenderingState<Disp> {
        let state::RenderingState {
            mut display,
            mut recent_frame_timestamps,
            mut last_fps_log_time,
        } = rendering_state;

        let canvas = display.get_draw_target();
        for drawer in components {
            drawer.draw_next_frame(canvas);
        }
        display = display.update_display();

        let now = std::time::Instant::now();
        recent_frame_timestamps.push_back(now);
        recent_frame_timestamps.retain_back(FRAME_TIME_HISTORY_SIZE);
        const LOG_THRESH: std::time::Duration = std::time::Duration::from_secs(1);
        if now - last_fps_log_time > LOG_THRESH {
            if let Some((renderer_fps, renderer_frametime)) =
                Self::compute_renderer_fps(&recent_frame_timestamps)
            {
                log::log!(
                    fps_log_lvl,
                    "Frame rate: {:.0} ({:.1} ms per frame)",
                    renderer_fps,
                    renderer_frametime
                );
            }

            // If display supports reading refresh rate, also log that
            if let Some(r) = display.get_refresh_rate() {
                log::log!(
                    fps_log_lvl,
                    "Refresh rate: {} (~{:.1} ms per frame)",
                    r,
                    1000.0 / r as f32,
                );
            }

            last_fps_log_time = now;
        }

        state::RenderingState {
            display,
            recent_frame_timestamps,
            last_fps_log_time,
        }
    }

    /// Update the given components and send a success response on the channel.
    fn set_components(
        components_to_update: &mut Vec<MovableComponentDrawer>,
        expiration_to_update: &mut Option<std::time::Instant>,
        new_component_params: ComponentCommandParams,
        success_sender: Sender<Result<(), CommandError>>,
        upload_manager: &Mutex<upload::UploadManager>,
        canvas_size: (u32, u32),
    ) {
        debug!(
            "Changing components. New size: {}, expiry {:?}",
            new_component_params.components.len(),
            new_component_params.expiration_time
        );

        match Self::make_component_drawers(new_component_params.components, upload_manager, canvas_size) {
            Ok(drawers) => {
                *components_to_update = drawers;
                *expiration_to_update = new_component_params.expiration_time;
                success_sender.send(Ok(())).unwrap();
            }
            Err(e) => {
                success_sender.send(Err(e.into())).unwrap();
            }
        }
    }

    /// Extract copies of the graphics components into a ComponentList and send it
    /// on the channel
    fn get_components(
        component_drawers: &[MovableComponentDrawer],
        expiration_time: Option<std::time::Instant>,
        response_sender: Sender<ComponentCommandParams>,
    ) {
        response_sender
            .send(ComponentCommandParams {
                components: component_drawers
                    .iter()
                    .map(|a| a.get_cloned_component())
                    .collect(),
                expiration_time,
            })
            .unwrap();
    }

    fn get_metrics(
        recent_frame_timestamps: &VecDeque<std::time::Instant>,
        display: &Disp,
        response_sender: Sender<GetMetricsCommandResult>,
    ) {
        let mut metric_info = MetricInfo {
            renderer_frame_rate: 0.0,
            display_refresh_rate: None,
        };
        if let Some((renderer_fps, _)) = Self::compute_renderer_fps(recent_frame_timestamps) {
            metric_info.renderer_frame_rate = renderer_fps;
        }

        // If display supports reading refresh rate, also read that
        if let Some(r) = display.get_refresh_rate() {
            metric_info.display_refresh_rate = Some(r as f32)
        }

        response_sender.send(Ok(metric_info)).unwrap();
    }

    /// Retrieve the current display config as json
    fn get_display_config(current_config: &Disp::ConfigParams, response_sender: Sender<String>) {
        response_sender
            .send(serde_json::to_string(current_config).unwrap())
            .unwrap();
    }

    /// Set the current display config as json
    fn set_display_config(
        current_config: &mut Disp::ConfigParams,
        new_config_json: String,
        response_sender: Sender<Result<(), CommandError>>,
    ) {
        log::info!("Setting display config to {}", new_config_json);
        match serde_json::from_str(&new_config_json) {
            Ok(parsed_cfg) => {
                *current_config = parsed_cfg;
                response_sender.send(Ok(())).unwrap();
            }
            Err(e) => {
                response_sender
                    .send(Err(CommandError::UserInputError(e.to_string())))
                    .unwrap();
            }
        }
    }

    /// Transform the list of component descriptions into a list of component drawers. These drawers hold
    /// all the info from the original component description, but also hold state needed for rendering
    fn make_component_drawers(
        from_components: ComponentList,
        upload_manager: &Mutex<upload::UploadManager>,
        canvas_size: (u32, u32),
    ) -> Result<Vec<MovableComponentDrawer>, draw::DrawerCreationError> {
        from_components
            .into_iter()
            .map(|a| draw::MovableComponentDrawer::from_component(a, upload_manager, canvas_size))
            .collect()
    }
}
