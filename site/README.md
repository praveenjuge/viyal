# viyal.praveenjuge.com

The Viyal website, built with Astro and served as static assets on Cloudflare Workers.

```sh
npm install
npm run dev     # local preview
npm run deploy  # build and deploy with the cf CLI
```

Workers Builds deploys it on every push to `main` that touches `site/`.
