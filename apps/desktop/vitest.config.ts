import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// Pure state/helpers and server-rendered component smoke tests run under Node.
// No extra DOM testing dependency is added beyond the approved PoC stack.
export default defineConfig({
  plugins: [react()],
  test: {
    environment: "node",
    include: ["src/**/*.test.{ts,tsx}"],
  },
});
