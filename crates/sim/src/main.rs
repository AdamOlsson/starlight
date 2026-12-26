use sim::{simulate, SimConfig};

fn main() {
    let mut config = SimConfig::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next().unwrap_or_else(|| {
            eprintln!("missing value for {arg}");
            std::process::exit(2);
        });
        match arg.as_str() {
            "--distance-mm" => config.distance_mm = value.parse().unwrap(),
            "--sequences" => config.sequences = value.parse().unwrap(),
            "--drop-every" => config.drop_every = Some(value.parse().unwrap()),
            "--mobile-ppm" => config.mobile_ppm = value.parse().unwrap(),
            "--base-ppm" => config.base_ppm = value.parse().unwrap(),
            "--jitter-units" => config.jitter_units = value.parse().unwrap(),
            "--antenna-delay-units" => {
                config.antenna_delay_units = value.parse().unwrap()
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
    }

    let result = simulate(config);
    for measurement in &result.measurements {
        println!(
            "status=ok raw_tof_units={} corrected_tof_units={} raw_mm={} corrected_mm={}",
            measurement.raw_tof_units,
            measurement.corrected_tof_units,
            measurement.raw_distance_mm,
            measurement.corrected_distance_mm
        );
    }
    println!(
        "summary measurements={} failed={} dropped={}",
        result.measurements.len(),
        result.failed_exchanges,
        result.dropped_frames
    );
}
