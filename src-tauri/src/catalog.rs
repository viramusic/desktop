//! Finds artists and albums by name. Deezer doesn't answer web pages, so the app asks for them here.
//! The ids are the ones Vira's artist and album pages already use.

use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

const API: &str = "https://api.deezer.com/search/";

#[derive(Serialize, Debug)]
pub struct Artist {
    id: u64,
    name: String,
    image: String,
}

#[derive(Serialize, Debug)]
pub struct Album {
    id: u64,
    title: String,
    cover: String,
    kind: String,
    artist: Artist,
}

#[derive(Serialize, Debug)]
pub struct Found {
    artists: Vec<Artist>,
    albums: Vec<Album>,
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

fn artist(v: &Value) -> Option<Artist> {
    Some(Artist { id: v["id"].as_u64()?, name: text(v, "name"), image: text(v, "picture_medium") })
}

fn album(v: &Value) -> Option<Album> {
    Some(Album {
        id: v["id"].as_u64()?,
        title: text(v, "title"),
        cover: text(v, "cover_big"),
        kind: text(v, "record_type"),
        artist: artist(&v["artist"])?,
    })
}

fn search<T>(kind: &str, query: &str, read: fn(&Value) -> Option<T>) -> Result<Vec<T>, String> {
    let body = vira_player::agent()?
        .get(&format!("{API}{kind}"))
        .query("q", query)
        .query("limit", "25")
        .timeout(Duration::from_secs(8))
        .call()
        .map_err(|_| "Couldn't reach the catalog")?
        .into_string()
        .map_err(|e| e.to_string())?;
    let json: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let items = json["data"].as_array().ok_or("The catalog is busy")?;
    Ok(items.iter().filter_map(read).collect())
}

fn find(query: String) -> Result<Found, String> {
    let words = query.clone();
    let albums = std::thread::spawn(move || search("album", &words, album));
    let artists = search("artist", &query, artist);
    let albums = albums.join().map_err(|_| "Search stopped")?;
    // One half is still worth showing when the other fails.
    match (artists, albums) {
        (Err(e), Err(_)) => Err(e),
        (artists, albums) => Ok(Found { artists: artists.unwrap_or_default(), albums: albums.unwrap_or_default() }),
    }
}

#[tauri::command]
pub async fn search_catalog(query: String) -> Result<Found, String> {
    let query: String = query.trim().chars().take(200).collect();
    if query.is_empty() {
        return Err("Nothing to search for".into());
    }
    tauri::async_runtime::spawn_blocking(move || find(query)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    /// Asks the real catalog, so it only runs when asked for: cargo test -- --ignored
    #[test]
    #[ignore]
    fn finds_artists_and_albums() {
        let found = super::find("scorpion drake & co".into()).unwrap();
        println!("{} artists, {} albums", found.artists.len(), found.albums.len());
        let found = super::find("scorpion drake".into()).unwrap();
        assert!(found.albums.iter().any(|a| a.title == "Scorpion" && a.artist.name == "Drake" && a.cover.starts_with("https://")));
        let found = super::find("beyoncé".into()).unwrap();
        assert_eq!(found.artists[0].name, "Beyoncé");
    }
}
