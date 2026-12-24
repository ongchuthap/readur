/// <reference types="vite/client" />

interface ImportMetaEnv {
  // Add more env variables as needed
  readonly VITE_API_URL?: string
  readonly VITE_APP_TITLE?: string
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}