/// <reference types="vite/client" />

declare module "node:fs" {
  export function readFileSync(path: string | URL, encoding: string): string;
}

declare module "*?raw" {
  const content: string;
  export default content;
}
