import { defineConfig } from "cf/config";

// An assets-only Worker: `astro build` writes static files to dist/ and `cf deploy ./dist` uploads them.
export default defineConfig({
  worker: {
    name: "viyal-site",
    compatibilityDate: "2026-12-19",
    assets: {
      htmlHandling: "drop-trailing-slash",
      notFoundHandling: "404-page",
    },
    domains: ["viyal.praveenjuge.com"],
  },
});
