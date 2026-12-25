/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Base URL of the Rust backend, e.g. http://127.0.0.1:8787 */
  readonly VITE_KOE_API_URL?: string;
}
