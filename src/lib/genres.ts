import type { Genre } from "./tauri";

/** Genre display labels (same as the Rust `Genre::label`). */
export const GENRE_LABEL: Record<Genre, string> = {
  news: "News",
  sports: "Sports",
  movies: "Movies",
  entertainment: "Entertainment",
  kids: "Kids",
  music: "Music",
  documentary: "Documentary",
  general: "General",
  other: "Other",
};
