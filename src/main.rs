use std::io::{self, Read, Write};
use std::process::ExitCode;

use laymark::{Options, Variable, hex_decode, recover_json};

mod mcp;
mod rpc;

const HELP: &str = "\
Recover the storage layout of an EVM contract from its runtime bytecode.

Usage:
  laymark [OPTIONS] <CODE>
  laymark [OPTIONS] --rpc <URL> <ADDRESS>
  laymark --serve [--budget-ms <MS>]
  laymark mcp

Arguments:
  <CODE>  runtime bytecode as hex, @FILE for a file holding the hex, or - for stdin

Options:
      --table            print a table instead of JSON
      --rpc <URL>        read the code of <ADDRESS> from a JSON-RPC endpoint (eth_getCode)
      --block <BLOCK>    block for --rpc: a number or a tag (default: latest)
      --budget-ms <MS>   analysis budget per contract in milliseconds (default: 40)
      --serve            read one hex code per line on stdin, write one JSON array per line
  -h, --help             print this help
  -V, --version          print the version

Commands:
  mcp  run as a Model Context Protocol server on stdio
";

struct Args {
    input: Option<String>,
    table: bool,
    rpc: Option<String>,
    block: String,
    serve: bool,
    budget_ms: u64,
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut a = Args {
        input: None,
        table: false,
        rpc: None,
        block: "latest".into(),
        serve: false,
        budget_ms: Options::default().budget_ms,
    };
    let mut it = std::env::args().skip(1);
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
            "--rpc" => a.rpc = Some(it.next().ok_or("--rpc needs a URL")?),
            "--block" => a.block = it.next().ok_or("--block needs a value")?,
            "--budget-ms" => {
                let v = it.next().ok_or("--budget-ms needs a value")?;
                a.budget_ms = v.parse().map_err(|_| format!("bad --budget-ms: {v}"))?;
                if a.budget_ms == 0 {
                    return Err("--budget-ms must be at least 1".into());
                }
            }
            "mcp" if a.input.is_none() => {
                mcp::serve();
                return Ok(None);
            }
            s if s.starts_with("--") => return Err(format!("unknown option: {s}")),
            _ if a.input.is_none() => a.input = Some(arg),
            _ => return Err(format!("unexpected argument: {arg}")),
        }
    }
    Ok(Some(a))
}

fn read_code(a: &Args) -> Result<Vec<u8>, String> {
    let input = a.input.as_deref().ok_or("no input; see laymark --help")?;
    let code = if let Some(url) = &a.rpc {
        rpc::get_code(url, input, &a.block)?
    } else {
        read_input(input)?
    };
    if code.len() > laymark::MAX_CODE_LEN {
        return Err(format!(
            "code is {} bytes, more than the {} laymark reads",
            code.len(),
            laymark::MAX_CODE_LEN
        ));
    }
    Ok(code)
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
    let short = |s: &str| {
        let h = s.trim_start_matches("0x").trim_start_matches('0');
        format!("0x{}", if h.is_empty() { "0" } else { h })
    };
    let kind = |v: &Variable| match v.kind {
        laymark::Kind::Scalar => "scalar",
        laymark::Kind::Map => "map",
        laymark::Kind::DynArray => "dyn_array",
        laymark::Kind::Bytes => "bytes",
        _ => "other",
    };
    let w = vars
        .iter()
        .map(|v| short(&v.slot).len())
        .max()
        .unwrap_or(4)
        .max(4);
    println!("{:<w$}  offset  width  kind       readers  writers", "slot");
    for v in vars {
        println!(
            "{:<w$}  {:>6}  {:>5}  {:<9}  {:>7}  {:>7}",
            short(&v.slot),
            v.offset,
            v.width,
            kind(v),
            v.readers.len(),
            v.writers.len()
        );
    }
}

fn serve(opts: &Options) {
    let stdin = io::stdin();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut line = String::new();
    while laymark::read_line_bounded(&mut reader, &mut line).unwrap_or(false) {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let json = match hex_decode(t) {
            Some(code) => recover_json(&code, opts),
            None => "[]".to_string(),
        };
        if writeln!(out, "{json}").and_then(|_| out.flush()).is_err() {
            break;
        }
    }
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
    let opts = Options {
        budget_ms: a.budget_ms,
    };
    if a.serve {
        serve(&opts);
        return ExitCode::SUCCESS;
    }
    let code = match read_code(&a) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("laymark: {e}");
            return ExitCode::from(2);
        }
    };
    let json = recover_json(&code, &opts);
    if a.table {
        let vars: Vec<Variable> = serde_json::from_str(&json).unwrap_or_default();
        print_table(&vars);
    } else {
        println!("{json}");
    }
    ExitCode::SUCCESS
}
