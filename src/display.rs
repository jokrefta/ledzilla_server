use std::fmt::Debug;

use embedded_graphics::pixelcolor::Rgb888;

#[cfg(feature = "led")]
pub use led::LedDisplayWrapper;
#[cfg(feature = "simulator")]
pub use simulator::{SimConfig, SimulatorDisplayWrapper};

pub trait GraphicsDisplay {
    type DrawTarget: embedded_graphics::draw_target::DrawTarget<Color = Rgb888, Error: Debug>;
    type ConfigParams: Debug;

    fn new(params: Self::ConfigParams) -> Self;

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

    #[derive(Debug, Clone)]
    pub struct SimConfig {
        pub width: u32,
        pub height: u32,
        pub scaling_factor: u32,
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

        fn new(params: Self::ConfigParams) -> Self {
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
            sim_instance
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
    use super::*;
    use rpi_led_panel::{Canvas, RGBMatrix};

    #[derive(Debug)]
    pub struct LedDisplayWrapper {
        matrix: RGBMatrix,
        current_canvas: Canvas,
    }
    impl LedDisplayWrapper {}

    impl GraphicsDisplay for LedDisplayWrapper {
        type DrawTarget = Canvas;
        type ConfigParams = rpi_led_panel::RGBMatrixConfig;

        fn new(params: Self::ConfigParams) -> Self {
            log::info!("Creating led display");
            let (matrix, current_canvas) =
                rpi_led_panel::RGBMatrix::new(params).expect("Matrix initialization failed");

            Self {
                matrix,
                current_canvas,
            }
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
