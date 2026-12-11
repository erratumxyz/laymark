use std::io::{self, Read, Write};
use std::process::ExitCode;

use laymark::{Line, Options, Variable, hex_decode};
use serde::Serialize;

mod analyze;
mod mcp;
mod rpc;

use analyze::{Answer, Chain, SINGLE_BUDGET_MS, Surface, analyze, short_slot};

const HELP: &str = "\
Recover the storage layout of an EVM contract from its runtime bytecode.

Usage:
  laymark [OPTIONS] <CODE>
  laymark [OPTIONS] --rpc <URL> <ADDRESS>
  laymark --serve [--budget-ms <MS> | --steps <N>]
  laymark mcp

Arguments:
  <CODE>  runtime bytecode as hex, @FILE for a file holding the hex, or - for stdin

Options:
      --table            print a table instead of JSON
      --rpc <URL>        read the code of <ADDRESS> from a JSON-RPC endpoint (eth_getCode)
      --block <BLOCK>    block for --rpc: a number or a tag (default: latest)
      --follow-proxy     with --rpc, if <ADDRESS> is a proxy, read its implementation and
                         analyse that
      --budget-ms <MS>   analysis budget per contract in milliseconds (default: 2000; 40 with
                         --serve)
      --steps <N>        a budget counted in steps of work (about one per EVM instruction)
                         instead of time: the same code and the same N give the same output
                         on any machine
      --serve            read one hex code per line on stdin, write one JSON object per line
  -h, --help             print this help
  -V, --version          print the version

Commands:
  mcp  run as a Model Context Protocol server on stdio

Budget: a contract analysed on its own (code or an address, here or over MCP) gets 2000 ms
unless --budget-ms or --steps says otherwise. --serve gets 40 ms per contract unless one of
them is given, so a bulk run stays fast.

Notes (a proxy, no storage found, a budget that ran out) go to stderr. Exit status: 0 on
success, 2 on bad input or no code.
";

struct Args {
    input: Option<String>,
    table: bool,
    rpc: Option<String>,
    block: Option<String>,
    follow_proxy: bool,
    serve: bool,
    budget_ms: Option<u64>,
    steps: Option<u64>,
}

impl Args {
    /// The analysis options: the flags if given, else the default of the mode (`--serve` keeps the
    /// library's short budget; one contract on its own gets `SINGLE_BUDGET_MS`).
    fn options(&self) -> Options {
        let o = if self.serve {
            Options::new()
        } else {
            Options::new().with_budget_ms(SINGLE_BUDGET_MS)
        };
        match (self.steps, self.budget_ms) {
            (Some(n), _) => o.with_steps(n),
            (None, Some(ms)) => o.with_budget_ms(ms),
            (None, None) => o,
        }
    }
}

fn positive(flag: &str, it: &mut impl Iterator<Item = String>) -> Result<u64, String> {
    let v = it.next().ok_or(format!("{flag} needs a value"))?;
    let n: u64 = v.parse().map_err(|_| format!("bad {flag}: {v}"))?;
    if n == 0 {
        return Err(format!("{flag} must be at least 1"));
    }
    Ok(n)
}

fn parse_args() -> Result<Option<Args>, String> {
    parse_from(std::env::args().skip(1))
}

fn parse_from(args: impl IntoIterator<Item = String>) -> Result<Option<Args>, String> {
    let mut a = Args {
        input: None,
        table: false,
        rpc: None,
        block: None,
        follow_proxy: false,
        serve: false,
        budget_ms: None,
        steps: None,
    };
    let mut it = args.into_iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(None);
            }
            "-V" | "--version" => {
                println!("laymark {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--table" => a.table = true,
            "--serve" => a.serve = true,
            "--follow-proxy" => a.follow_proxy = true,
            "--rpc" => a.rpc = Some(it.next().ok_or("--rpc needs a URL")?),
            "--block" => a.block = Some(it.next().ok_or("--block needs a value")?),
            "--budget-ms" => a.budget_ms = Some(positive("--budget-ms", &mut it)?),
            "--steps" => a.steps = Some(positive("--steps", &mut it)?),
            "mcp" if a.input.is_none() => {
                mcp::serve();
                return Ok(None);
            }
            s if s.starts_with("--") => return Err(format!("unknown option: {s}")),
            _ if a.input.is_none() => a.input = Some(arg),
            _ => return Err(format!("unexpected argument: {}", rpc::shown(&arg))),
        }
    }
    if a.steps.is_some() && a.budget_ms.is_some() {
        return Err("--steps and --budget-ms are two ways to set the budget; use one".into());
    }
    if a.serve && (a.input.is_some() || a.rpc.is_some() || a.table) {
        return Err(
            "--serve reads bytecode from stdin and takes only --budget-ms or --steps".into(),
        );
    }
    if a.block.is_some() && a.rpc.is_none() {
        return Err("--block picks the block to read from a chain, so it needs --rpc".into());
    }
    if a.follow_proxy && a.rpc.is_none() {
        return Err(
            "--follow-proxy reads the implementation from a chain, so it needs --rpc".into(),
        );
    }
    Ok(Some(a))
}

fn read_input(input: &str) -> Result<Vec<u8>, String> {
    let text = if input == "-" {
        let mut s = String::new();
        io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        s
    } else if let Some(path) = input.strip_prefix('@') {
        std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?
    } else {
        input.to_string()
    };
    hex_decode(text.trim()).ok_or_else(|| "input is not hex".to_string())
}

fn print_table(vars: &[Variable]) {
    let slot_text = short_slot;
    let kind = |v: &Variable| match v.kind {
        laymark::Kind::Scalar => "scalar",
        laymark::Kind::Map => "map",
        laymark::Kind::DynArray => "dyn_array",
        laymark::Kind::Bytes => "bytes",
        _ => "other",
    };
    let w = vars
        .iter()
        .map(|v| slot_text(&v.slot).chars().count())
        .max()
        .unwrap_or(4)
        .max(4);
    println!("{:<w$}  offset  width  kind       readers  writers", "slot");
    for v in vars {
        println!(
            "{:<w$}  {:>6}  {:>5}  {:<9}  {:>7}  {:>7}",
            slot_text(&v.slot),
            v.offset,
            v.width,
            kind(v),
            v.readers.len(),
            v.writers.len()
        );
    }
}

/// A `--serve` line that failed.
#[derive(Serialize)]
struct Failure {
    error: String,
}

fn serve_line(line: &str, status: Line, opts: &Options) -> String {
    let fail = |error: String| serde_json::to_string(&Failure { error }).expect("serializes");
    if status == Line::TooLong {
        return fail(format!(
            "line is longer than the {} bytes laymark reads",
            laymark::MAX_LINE
        ));
    }
    let t = line.trim();
    if t.is_empty() {
        return fail("blank line: expected hex runtime code".into());
    }
    let Some(code) = hex_decode(t) else {
        return fail("input is not hex".into());
    };
    match analyze(code, opts, None, false, Surface::Serve) {
        Ok(r) => serde_json::to_string(&Answer {
            variables: &r.variables,
            truncated: r.truncated,
            note: (!r.notes.is_empty()).then(|| r.notes.join("; ")),
        })
        .expect("serializes"),
        Err(e) => fail(e),
    }
}

/// Reads one hex code per line and writes exactly one JSON object per line, so that line N of the
/// output answers line N of the input: a layout, or an error.
fn serve(opts: &Options) {
    let stdin = io::stdin();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut line = String::new();
    loop {
        let status = match laymark::read_line_bounded(&mut reader, &mut line) {
            Ok(Line::Eof) | Err(_) => break,
            Ok(s) => s,
        };
        let reply = serve_line(&line, status, opts);
        if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
}

fn budget_text(a: &Args) -> String {
    let o = a.options();
    match o.steps {
        Some(n) => format!("{n}-step"),
        None => format!("{} ms", o.budget_ms),
    }
}

fn run(a: &Args) -> Result<(), String> {
    let input = a.input.as_deref().ok_or("no input; see laymark --help")?;
    let opts = a.options();
    let (code, chain_args) = if let Some(url) = &a.rpc {
        let block = rpc::normalize_block(a.block.as_deref().unwrap_or("latest"))
            .map_err(|e| format!("bad --block: {e}"))?;
        let address = rpc::parse_address(input).map_err(|e| format!("bad address: {e}"))?;
        let code = rpc::get_code(url, input, &block)?;
        (code, Some((url.as_str(), address, block)))
    } else {
        (read_input(input)?, None)
    };
    let chain = chain_args.as_ref().map(|(url, address, block)| Chain {
        url,
        address: *address,
        block,
    });
    let report = analyze(code, &opts, chain.as_ref(), a.follow_proxy, Surface::Cli)?;
    if a.table {
        print_table(&report.variables);
    } else {
        println!(
            "{}",
            serde_json::to_string(&report.variables).expect("serializes")
        );
    }
    for note in &report.notes {
        eprintln!("laymark: {note}");
    }
    if report.truncated {
        let flag = if a.steps.is_some() {
            "--steps"
        } else {
            "--budget-ms"
        };
        eprintln!(
            "laymark: the analysis hit its {} budget before it finished, so the layout may be \
incomplete; rerun with a larger {flag}",
            budget_text(a)
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    std::panic::set_hook(Box::new(|_| {}));
    let a = match parse_args() {
        Ok(Some(a)) => a,
        Ok(None) => return ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("laymark: {e}");
            return ExitCode::from(2);
        }
    };
    if a.serve {
        serve(&a.options());
        return ExitCode::SUCCESS;
    }
    match run(&a) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("laymark: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(args: &[&str]) -> Options {
        parse_from(args.iter().map(|s| s.to_string()))
            .unwrap()
            .unwrap()
            .options()
    }

    #[test]
    fn one_contract_on_its_own_gets_two_seconds() {
        assert_eq!(options(&["0x00"]).budget_ms, 2000);
        assert_eq!(options(&["--table", "@code.hex"]).budget_ms, 2000);
        assert_eq!(options(&["--rpc", "http://x", "0xabc"]).budget_ms, 2000);
        assert_eq!(options(&["0x00"]).steps, None);
    }

    #[test]
    fn serve_keeps_the_library_default() {
        assert_eq!(options(&["--serve"]).budget_ms, 40);
        assert_eq!(options(&["--serve"]), Options::new());
    }

    #[test]
    fn the_flags_override_either_default() {
        assert_eq!(options(&["--budget-ms", "40", "0x00"]).budget_ms, 40);
        assert_eq!(options(&["--serve", "--budget-ms", "3000"]).budget_ms, 3000);
        assert_eq!(options(&["--steps", "7", "0x00"]).steps, Some(7));
        assert_eq!(options(&["--serve", "--steps", "7"]).steps, Some(7));
    }

    #[test]
    fn the_help_states_both_defaults() {
        assert!(HELP.contains("gets 2000 ms"), "{HELP}");
        assert!(HELP.contains("--serve gets 40 ms"), "{HELP}");
    }
}
