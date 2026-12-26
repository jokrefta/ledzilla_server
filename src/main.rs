use std::process::ExitCode;

use ledzilla_server::*;

use crate::config_parse::ConfigParser;

mod config_parse;

fn main() -> ExitCode {
    if let Err(e) = simple_logger::SimpleLogger::new()
        .with_level(log::LevelFilter::Info)
        .env()
        .with_module_level("multipart", log::LevelFilter::Warn)
        .with_local_timestamps()
        .with_timestamp_format(time::macros::format_description!("[hour]:[minute]:[second]"))
        .init()
    {
        eprintln!("Failed to initialize logger! {}", e);
        return ExitCode::FAILURE;
    }

    log::error!("error logging enabled");
    log::warn!("warn logging enabled");
    log::info!("info logging enabled");
    log::debug!("debug logging enabled");
    log::trace!("trace logging enabled");

    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        eprintln!("Usage: {} <config filename>", args[0]);
        return ExitCode::FAILURE;
    }

    let config_parser = match ConfigParser::from_file(args[1].clone()) {
        Ok(c) => c,
        Err(e) => {
            log::error!("{}", e);
            return ExitCode::FAILURE;
        }
    };
    let gen_params = config_parser.get_general_config();

    if gen_params.use_sim {
        #[cfg(not(feature = "simulator"))]
        panic!("Not compiled with simulator support!");
        #[cfg(feature = "simulator")]
        run_server::<display::SimulatorDisplayWrapper>(
            config_parser.get_sim_config(),
            config_parser.get_ledzilla_config(),
        );
    } else {
        #[cfg(not(feature = "led"))]
        panic!("Not compiled with led support!");
        #[cfg(feature = "led")]
        run_server::<display::LedDisplayWrapper>(
            config_parser.get_led_config().unwrap(),
            config_parser.get_ledzilla_config(),
        );
    }

    // Server will run forever, so commenting this
    // ExitCode::SUCCESS
}
