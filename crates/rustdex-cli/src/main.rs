use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "rustdex",
    version,
    about = "Rustdex — a Codebase Context Understanding Engine (CCUE)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize a .rudex/ workspace and a .rudexignore in the current directory.
    Init {
        /// Directory to initialize (defaults to the current directory).
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Reinitialize even if a .rudex/ already exists.
        #[arg(long)]
        force: bool,
    },
    /// Index (or re-index) the codebase into the knowledge graph.
    Index {
        /// Reparse every file, ignoring content-hash caching.
        #[arg(long)]
        full: bool,
    },
    /// Hybrid semantic + lexical search over the codebase.
    Query {
        /// The natural-language or keyword query.
        text: String,
        /// Number of results.
        #[arg(short, default_value_t = 10)]
        k: usize,
        /// Expand results with their immediate graph neighbors.
        #[arg(long)]
        graph: bool,
        /// Emit results as JSON (for AI agents).
        #[arg(long)]
        json: bool,
    },
    /// Query the graph around a symbol (callers / callees / neighborhood).
    Graph {
        /// Symbol name or qualified name (e.g. `checkout` or `OrderService::checkout`).
        symbol: String,
        /// Show callers instead of callees.
        #[arg(long)]
        callers: bool,
        /// Show callees (default).
        #[arg(long)]
        callees: bool,
        /// Show the full neighborhood within N hops.
        #[arg(long)]
        depth: Option<usize>,
    },
    /// Export the whole graph (json or dot), or regenerate overview.html.
    Export {
        #[arg(long, default_value = "json")]
        format: String,
    },
    /// Watch the codebase and keep the index updated in realtime.
    Watch {
        /// Debounce window in milliseconds.
        #[arg(long, default_value_t = 400)]
        debounce: u64,
    },
    /// Show index statistics and health.
    Status,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .with_target(false)
        .without_time()
        .init();

    let cli = Cli::parse();
    match cli.command {
        Command::Init { path, force } => cmd_init(path, force),
        Command::Index { full } => cmd_index(full),
        Command::Query {
            text,
            k,
            graph,
            json,
        } => cmd_query(text, k, graph, json),
        Command::Graph {
            symbol,
            callers,
            callees,
            depth,
        } => cmd_graph(symbol, callers, callees, depth),
        Command::Export { format } => cmd_export(format),
        Command::Watch { debounce } => cmd_watch(debounce),
        Command::Status => cmd_status(),
    }
}

fn cmd_watch(debounce: u64) -> Result<()> {
    let mut engine = rustdex::Engine::open(std::env::current_dir()?)?;
    rustdex::watch::watch(&mut engine, debounce)
}

fn cmd_query(text: String, k: usize, graph: bool, json: bool) -> Result<()> {
    let engine = rustdex::Engine::open(std::env::current_dir()?)?;
    let results = engine.search(&text, k, graph)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&results)?);
        return Ok(());
    }
    if results.is_empty() {
        println!("No results for `{text}`.");
        return Ok(());
    }
    println!("Results for `{text}`:");
    for r in results {
        println!(
            "  {:>5.3} [{}] {} ({}:{})  ·{}",
            r.score, r.kind, r.qualified_name, r.path, r.line, r.via
        );
    }
    Ok(())
}

fn cmd_graph(symbol: String, callers: bool, callees: bool, depth: Option<usize>) -> Result<()> {
    let engine = rustdex::Engine::open(std::env::current_dir()?)?;
    let graph = engine.graph()?;
    if let Some(d) = depth {
        let nodes = graph.neighborhood(&symbol, d);
        println!("Neighborhood of `{symbol}` within {d} hops ({} nodes):", nodes.len());
        for n in nodes {
            println!("  [{}] {} ({}:{})", n.kind, n.qualified_name, n.path, n.start_line);
        }
        return Ok(());
    }
    let want_callers = callers && !callees;
    let nodes = if want_callers {
        println!("Callers of `{symbol}`:");
        graph.callers(&symbol)
    } else {
        println!("Callees of `{symbol}`:");
        graph.callees(&symbol)
    };
    if nodes.is_empty() {
        println!("  (none found)");
    }
    for n in nodes {
        println!("  [{}] {} ({}:{})", n.kind, n.qualified_name, n.path, n.start_line);
    }
    Ok(())
}

fn cmd_export(format: String) -> Result<()> {
    let engine = rustdex::Engine::open(std::env::current_dir()?)?;
    let graph = engine.graph()?;
    match format.as_str() {
        "json" => println!("{}", serde_json::to_string_pretty(&graph.to_export())?),
        "dot" => println!("{}", graph.to_dot()),
        "html" => {
            engine.write_overview()?;
            println!("Wrote {}", engine.paths.overview_path().display());
        }
        other => anyhow::bail!("unknown format `{other}` (expected json|dot|html)"),
    }
    Ok(())
}

fn cmd_index(full: bool) -> Result<()> {
    let mut engine = rustdex::Engine::open(std::env::current_dir()?)?;
    let report = engine.index(full)?;
    println!(
        "Indexed: {} scanned, {} changed, {} removed → {} nodes, {} edges",
        report.scanned, report.changed, report.removed, report.nodes, report.edges
    );
    Ok(())
}

fn cmd_init(path: PathBuf, force: bool) -> Result<()> {
    let engine = rustdex::Engine::init(&path, force)?;
    println!(
        "Initialized Rustdex at {}",
        engine.paths.rudex_dir().display()
    );
    println!("  created {}", engine.paths.ignore_file().display());
    println!("  created {}", engine.paths.config_path().display());
    println!("  created {}", engine.paths.db_path().display());
    println!("\nNext: `rustdex status` (indexing arrives in M2).");
    Ok(())
}

fn cmd_status() -> Result<()> {
    let engine = rustdex::Engine::open(std::env::current_dir()?)?;
    let s = engine.stats()?;
    println!("Rustdex workspace: {}", s.root.display());
    println!("  schema version : {}", s.schema_version);
    println!("  embed backend  : {}", s.embed_backend);
    println!("  files          : {}", s.files);
    println!("  nodes          : {}", s.nodes);
    println!("  edges          : {}", s.edges);
    println!("  embeddings     : {}", s.embeddings);
    println!(
        "  last index     : {}",
        s.last_index.as_deref().unwrap_or("never")
    );
    Ok(())
}
