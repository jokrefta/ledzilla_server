#[cfg(feature = "led")]
use ledzilla_server::display::LedHwConfig;

use serde::Deserialize;

#[cfg(feature = "simulator")]
use ledzilla_server::display::SimConfig;

#[derive(Debug, Clone)]
pub struct ConfigParser {
    parsed_config: ParsedConfig,
}

impl ConfigParser {
    pub fn from_file(filename: String) -> Result<Self, String> {
        let contents = std::fs::read_to_string(filename).map_err(|e| e.to_string())?;
        let parsed: ParsedConfig = toml::from_str(&contents).map_err(|e| e.to_string())?;
        Ok(ConfigParser {
            parsed_config: parsed,
        })
    }

    pub fn get_general_config(&self) -> GeneralConfig {
        self.parsed_config.general_config.clone()
    }

    #[cfg(feature = "simulator")]
    pub fn get_sim_config(&self) -> SimConfig {
        self.parsed_config.sim_config.clone()
    }

    #[cfg(feature = "led")]
    pub fn get_led_config(&self) -> LedHwConfig {
        self.parsed_config.led_config.clone()
    }

    pub fn get_ledzilla_config(&self) -> ledzilla_server::LedzillaServerConfig {
        let parsed_ledzilla_config = &self.parsed_config.ledzilla_config;
        ledzilla_server::LedzillaServerConfig {
            ip: parsed_ledzilla_config.server_ip.clone(),
            port: parsed_ledzilla_config.server_port,
            canvas_size: (
                parsed_ledzilla_config.canvas_width,
                parsed_ledzilla_config.canvas_height,
            ),
            content_root: parsed_ledzilla_config.web_content_path.clone(),
            fps_log_lvl: parsed_ledzilla_config.fps_log_lvl,
        }
    }
}

////////////////////////////////////////////

fn default_ip() -> String {
    "127.0.0.1".to_string()
}
fn default_port() -> u16 {
    8080
}

#[derive(Debug, Clone, Deserialize)]
struct ParsedConfig {
    general_config: GeneralConfig,
    ledzilla_config: ParsedLedzillaConfig,

    #[cfg(feature = "led")]
    led_config: LedHwConfig,

    #[cfg(feature = "simulator")]
    sim_config: SimConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeneralConfig {
    pub use_sim: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ParsedLedzillaConfig {
    // TODO add verification that they match up at least for sim mode
    /// Canvas width should match the corresponding parameters in the simulator or led config
    pub canvas_width: u32,
    /// Canvas height should match the corresponding parameters in the simulator or led config
    pub canvas_height: u32,

    pub fps_log_lvl: log::Level,

    #[serde(default = "default_ip")]
    pub server_ip: String,
    #[serde(default = "default_port")]
    pub server_port: u16,

    /// Path to root of web content
    pub web_content_path: String,
}
