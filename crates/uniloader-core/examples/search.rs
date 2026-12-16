use uniloader_core::catalog::{search, Kind, Query};

fn main() {
    let text = std::env::args().nth(1).unwrap_or_else(|| "sodium".into());
    let key = std::env::var("CURSEFORGE_API_KEY").ok();
    let r = search(
        &Query {
            text,
            kind: Kind::Mod,
            game_version: Some("1.20.1".into()),
            loader: None,
            page: 0,
            page_size: 5,
            curseforge: true,
            modrinth: true,
        },
        key.as_deref(),
    );
    for h in &r.hits {
        println!(
            "[{}] {} by {} ({} downloads)",
            h.source.label(),
            h.title,
            h.author,
            h.downloads
        );
    }
    for e in &r.errors {
        println!("note: {e}");
    }
}
