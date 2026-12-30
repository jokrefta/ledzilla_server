use std::fmt::Debug;

use embedded_graphics::pixelcolor::Rgb888;
use serde::{Deserialize, Serialize};

#[cfg(feature = "led")]
pub use led::{LedDisplayWrapper, LedHwConfig};
#[cfg(feature = "simulator")]
pub use simulator::{SimConfig, SimulatorDisplayWrapper};

fn default_fps() -> u32 {
    75
}

pub trait GraphicsDisplay {
    type DrawTarget: embedded_graphics::draw_target::DrawTarget<Color = Rgb888, Error: Debug>;
    type ConfigParams: Debug;

    fn try_create(params: Self::ConfigParams) -> Result<Self, String>
    where
        Self: Sized;

    /// Call this to get a canvas to draw onto, then call update_display
    fn get_draw_target(&mut self) -> &mut Self::DrawTarget;

    fn update_display(self) -> Self
    where
        Self: Sized;

    fn received_exit_event(&self) -> bool {
        false
    }

    fn get_refresh_rate(&self) -> Option<u32> {
        None
    }
}

#[cfg(feature = "simulator")]
mod simulator {
    use super::*;
    use embedded_graphics::draw_target::DrawTarget;
    use embedded_graphics::pixelcolor::{Rgb888, RgbColor};
    use embedded_graphics_simulator::{OutputSettingsBuilder, SimulatorDisplay, SimulatorEvent, Window};

    #[derive(Debug, Clone, Deserialize, Serialize)]
    pub struct SimConfig {
        pub width: u32,
        pub height: u32,
        pub scaling_factor: u32,
        #[serde(default = "default_fps")]
        pub target_fps: u32,
    }

    pub struct SimulatorDisplayWrapper {
        window: Window,
        canvas: SimulatorDisplay<Rgb888>,
    }

    impl SimulatorDisplayWrapper {}

    impl Debug for SimulatorDisplayWrapper {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "SimulatorDisplayWrapper {{...}}")
        }
    }

    impl GraphicsDisplay for SimulatorDisplayWrapper {
        type DrawTarget = SimulatorDisplay<Rgb888>;
        type ConfigParams = SimConfig;

        fn try_create(params: Self::ConfigParams) -> Result<Self, String> {
            if params.scaling_factor == 0 {
                return Err("Scaling factor must be positive".to_string());
            }

            let canvas = Self::DrawTarget::new(embedded_graphics::geometry::Size::new(
                params.width,
                params.height,
            ));

            let output_settings = OutputSettingsBuilder::new()
                .scale(params.scaling_factor)
                .pixel_spacing(1)
                .build();

            log::info!("Creating simulator window");
            let mut window = Window::new("Ledzilla Sim", &output_settings);
            window.set_max_fps(params.target_fps);

            let mut sim_instance = Self { canvas, window };
            // Call update once so that the window actually appears
            sim_instance = sim_instance.update_display();
            Ok(sim_instance)
        }

        fn get_draw_target(&mut self) -> &mut SimulatorDisplay<Rgb888> {
            &mut self.canvas
        }

        fn update_display(mut self) -> Self {
            self.window.update(&self.canvas);
            self.canvas.clear(Rgb888::BLACK).unwrap();
            self
        }

        fn received_exit_event(&self) -> bool {
            self.window.events().any(|e| e == SimulatorEvent::Quit)
        }
    }
}

#[cfg(feature = "led")]
mod led {
    use std::str::FromStr;

    use super::*;
    use rpi_led_panel::{Canvas, RGBMatrix};

    #[derive(Debug, Clone, Deserialize, Serialize)]
    pub struct LedHwConfig {
        rows: usize,
        cols: usize,
        chain_length: Option<usize>,
        num_chains: Option<usize>,
        pwm_bits: Option<usize>,
        pwm_dither_bits: Option<usize>,
        pwm_lsb_ns: Option<u32>,
        gpio_slowdown: Option<u32>,
        pixel_mappers: Option<Vec<String>>,
        brightness: Option<u8>,

        #[serde(default = "default_fps")]
        refresh_rate: u32,
    }

    impl TryFrom<LedHwConfig> for rpi_led_panel::RGBMatrixConfig {
        type Error = String;
        fn try_from(from_cfg: LedHwConfig) -> Result<Self, Self::Error> {
            let mut converted = rpi_led_panel::RGBMatrixConfig::default();

            converted.rows = from_cfg.rows;
            converted.cols = from_cfg.cols;
            converted.chain_length = from_cfg.chain_length.unwrap_or(converted.chain_length);
            converted.parallel = from_cfg.num_chains.unwrap_or(converted.parallel);
            converted.pwm_bits = from_cfg.pwm_bits.unwrap_or(converted.pwm_bits);
            converted.pwm_lsb_nanoseconds = from_cfg.pwm_lsb_ns.unwrap_or(converted.pwm_lsb_nanoseconds);
            converted.dither_bits = from_cfg.pwm_dither_bits.unwrap_or(converted.dither_bits);
            converted.slowdown = from_cfg.gpio_slowdown;
            if let Some(arr) = from_cfg.pixel_mappers.as_ref() {
                for s in arr {
                    let mapper = rpi_led_panel::NamedPixelMapperType::from_str(s).map_err(|e| e.to_string());
                    converted.pixelmapper.push(mapper?);
                }
            }
            converted.led_brightness = from_cfg.brightness.unwrap_or(converted.led_brightness);

            converted.refresh_rate = from_cfg.refresh_rate as usize;

            // In old rpi_led_panel versions this was not defaulted properly so set it explicitly to be safe
            converted.hardware_mapping = rpi_led_panel::HardwareMapping::regular();

            // Need to keep sudo privs to be able to turn display off/on multiple times. TODO make use of the new suspend capability in rpi_led_panel
            converted.no_drop_privs = true;

            Ok(converted)
        }
    }

    #[derive(Debug)]
    pub struct LedDisplayWrapper {
        matrix: RGBMatrix,
        current_canvas: Canvas,
    }
    impl LedDisplayWrapper {}

    impl GraphicsDisplay for LedDisplayWrapper {
        type DrawTarget = Canvas;
        type ConfigParams = LedHwConfig;

        fn try_create(params: Self::ConfigParams) -> Result<Self, String> {
            log::info!("Creating led display");
            let matrix_config: rpi_led_panel::RGBMatrixConfig = params.try_into()?;
            let (matrix, current_canvas) =
                rpi_led_panel::RGBMatrix::new(matrix_config).map_err(|e| e.to_string())?;

            Ok(Self {
                matrix,
                current_canvas,
            })
        }

        fn get_draw_target(&mut self) -> &mut Canvas {
            &mut self.current_canvas
        }

        fn update_display(mut self) -> Self {
            self.current_canvas = self.matrix.update_on_vsync(self.current_canvas).unwrap();
            self
        }

        fn get_refresh_rate(&self) -> Option<u32> {
            Some(self.matrix.framerate() as u32)
        }
    }
}
