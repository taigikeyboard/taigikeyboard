//! What this process has used so far, for the typing latency benchmarks
//! (`tools/typing_latency.py`). Asked of the system's own tools, which needs no
//! `unsafe` and no dependency.

use std::process::Command;

/// Processor time used since the process started and memory it holds now.
#[derive(Clone, Copy, Debug)]
pub struct ProcessUsage {
    /// User and system processor time over every thread, in milliseconds;
    /// 10 ms steps, except on Windows.
    pub cpu_ms: f64,
    /// Resident memory in bytes: what is mapped and read counts too, as the
    /// dictionaries are.
    pub memory_bytes: f64,
}

/// The usage of this process.
///
/// # Panics
/// When the system's answer cannot be read.
pub fn process_usage() -> ProcessUsage {
    let id = std::process::id().to_string();
    if cfg!(any(target_os = "linux", target_os = "android")) {
        let read = |file: &str| {
            std::fs::read_to_string(format!("/proc/self/{file}")).expect("read /proc/self")
        };
        let stat = read("stat");
        // proc(5): after the parenthesized name, utime and stime are fields 14
        // and 15 of the line, in ticks of 10 ms.
        let after_name = stat.rsplit(')').next().expect("a name");
        let ticks: f64 = after_name
            .split_whitespace()
            .skip(11)
            .take(2)
            .map(number)
            .sum();
        let status = read("status");
        let resident = status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:"))
            .expect("VmRSS");
        return ProcessUsage {
            cpu_ms: ticks * 10.0,
            memory_bytes: number(resident.trim().trim_end_matches(" kB")) * 1024.0,
        };
    }
    let text = if cfg!(windows) {
        let script = format!(
            "$p = Get-Process -Id {id}; '{{0}} {{1}}' -f [long]$p.TotalProcessorTime.TotalMilliseconds, $p.WorkingSet64"
        );
        answer(Command::new("powershell").args(["-NoProfile", "-Command", &script]))
    } else {
        answer(Command::new("/bin/ps").args(["-o", "time=,rss=", "-p", &id]))
    };
    let mut fields = text.split_whitespace();
    let (time, memory) = (fields.next().expect("time"), fields.next().expect("memory"));
    if cfg!(windows) {
        return ProcessUsage {
            cpu_ms: number(time),
            memory_bytes: number(memory),
        };
    }
    // `minutes:seconds.hundredths`, then kilobytes.
    let (minutes, seconds) = time.rsplit_once(':').expect("a time");
    ProcessUsage {
        cpu_ms: (number(minutes) * 60.0 + number(seconds)) * 1000.0,
        memory_bytes: number(memory) * 1024.0,
    }
}

fn answer(command: &mut Command) -> String {
    let output = command.output().expect("the system tool runs");
    assert!(output.status.success(), "{command:?}: {output:?}");
    String::from_utf8(output.stdout).expect("UTF-8")
}

fn number(text: &str) -> f64 {
    text.parse()
        .unwrap_or_else(|_| panic!("not a number: {text:?}"))
}
