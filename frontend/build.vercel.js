// Compilación de la web publicada (`npm run build:vercel`), con los servicios de
// Rust encendidos. Quitar uno de la lista devuelve esa parte a Supabase directo.
// Está aquí y no en vercel.json porque allí buildCommand admite 256 caracteres.
import process from "node:process";
import { build } from "vite";

const RUST_SWITCHES = [
  "VITE_RUST_CATALOG_BOOKS",
  "VITE_RUST_CATALOG_FILTERS",
  "VITE_RUST_CLUBS",
  "VITE_RUST_COLLECTIONS",
  "VITE_RUST_EDITOR",
  "VITE_RUST_EXPLORE",
  "VITE_RUST_HOME",
  "VITE_RUST_LIBRARY",
  "VITE_RUST_NOTEBOOK",
  "VITE_RUST_PROFILE",
  "VITE_RUST_READER",
  "VITE_RUST_REVIEWS",
  "VITE_RUST_SOCIAL",
];

for (const name of RUST_SWITCHES) process.env[name] = "true";

await build();
