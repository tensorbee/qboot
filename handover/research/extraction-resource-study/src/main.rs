#![forbid(unsafe_code)]
use std::{hint::black_box, io::{self, Write}, time::Instant};
use rustix::process::{getrlimit, setrlimit, Resource, Rlimit};
fn limit(resource: Resource, soft: u64, hard: u64) -> bool {
    println!("before {resource:?} {:?}", getrlimit(resource));
    let result = setrlimit(resource, Rlimit { current: Some(soft), maximum: Some(hard) });
    println!("set {resource:?} {result:?}");
    println!("after {resource:?} {:?}", getrlimit(resource));
    let _ = io::stdout().flush();
    result.is_ok()
}
fn main() {
    let _ = setrlimit(Resource::Core, Rlimit {current: Some(0), maximum: Some(0)});
    match std::env::args().nth(1).as_deref() {
        Some("memory") | Some("memory-headroom") => {
            let bytes = if std::env::args().nth(1).as_deref() == Some("memory-headroom") {
                println!("ready_for_limit"); let _ = io::stdout().flush();
                let mut line = String::new();
                if io::stdin().read_line(&mut line).is_err() {return;}
                let Ok(bytes) = line.trim().parse::<u64>() else {return;};
                bytes
            } else {std::env::args().nth(2).and_then(|s| s.parse::<u64>().ok()).unwrap_or(64) * 1024 * 1024};
            let resource = if std::env::args().nth(3).as_deref() == Some("data") {Resource::Data} else {Resource::As};
            let succeeded = limit(resource, bytes, bytes);
            let start = Instant::now();
            let mut chunks: Vec<Vec<u8>> = Vec::new();
            for chunk in 0..16 {
                let mut next = Vec::new();
                if let Err(error) = next.try_reserve_exact(8 * 1024 * 1024) {
                    println!("allocation_refused after_mib={} error={error}", chunk * 8);
                    return;
                }
                next.resize(8 * 1024 * 1024, 0u8);
                for byte in &mut next { *black_box(byte) = 1; }
                chunks.push(next);
                println!("touched_mib={}", (chunk+1)*8);
            }
            black_box(&chunks);
            println!("reached_independent_cap_mib=128 configured={succeeded} elapsed_ms={}", start.elapsed().as_millis());
        }
        Some("baseline") => { println!("ready"); let _ = io::stdout().flush(); std::thread::sleep(std::time::Duration::from_secs(3)); }
        Some("cpu") => {
            if !limit(Resource::Cpu, 1, 2) { return; }
            let start = Instant::now();
            let mut accumulator = 0u64;
            while start.elapsed().as_secs_f64() < 5.0 {
                for _ in 0..100_000 { accumulator = black_box(accumulator.wrapping_add(1)); }
            }
            println!("unexpected_fallback_completion accumulator={accumulator}");
        }
        _ => println!("expected memory or cpu"),
    }
}
