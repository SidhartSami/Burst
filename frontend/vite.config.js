import { defineConfig } from "vite";
import pkg from "./package.json";
import react from "@vitejs/plugin-react";

export default defineConfig({
  define: { __BURST_VERSION__: JSON.stringify(pkg.version) },
  plugins: [react()],
  server: {
    port: 5173
  }
});
