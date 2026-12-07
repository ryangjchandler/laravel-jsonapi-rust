# Documentation site

A [VitePress](https://vitepress.dev) site built from the Markdown in [`../docs`](../docs), with local search. Edit the guides in `docs/`; this directory holds only the site's configuration.

```sh
npm install
npm run dev     # http://localhost:5173, reloading as you edit docs/
npm run build   # writes the site to .vitepress/dist
npm start       # serves .vitepress/dist on $PORT (default 3000)
```

A link that doesn't resolve fails the build, so run `npm run build` after changing the docs.

## Deploying to Laravel Cloud

Create an application from this repository and choose `site` as its root directory. Cloud detects the Node.js runtime from `package-lock.json`. Then set:

- **Build command:** `npm ci --audit false && npm run build`
- **Start command:** `npm start`

`server.js` serves the built pages on `PORT` over IPv4 and IPv6, as Cloud expects, with long-lived caching for the hashed files in `/assets`. Every push to `main` that Cloud deploys rebuilds the site from `docs/`.
