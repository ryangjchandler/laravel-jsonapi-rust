import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vitepress'

const repository = 'https://github.com/ryangjchandler/laravel-jsonapi-rust'
const logo = `data:image/svg+xml;base64,${readFileSync(new URL('./logo.svg', import.meta.url)).toString('base64')}`

export default defineConfig({
  srcDir: '../docs',
  // `docs/README.md` is the table of contents on GitHub; on the site, the sidebar replaces it.
  srcExclude: ['README.md'],
  rewrites: {
    'introduction.md': 'index.md',
  },
  title: 'Laravel JSON:API for Rust',
  description: 'JSON:API resources and automatic OpenAPI documentation for Laravel Rust applications.',
  head: [
    ['link', { rel: 'icon', type: 'image/svg+xml', href: logo }],
    ['meta', { name: 'theme-color', content: '#f53003' }],
  ],
  lastUpdated: true,
  vite: {
    // `docs` has no `node_modules` above it, so resolve Vue from the site's own dependencies.
    resolve: {
      alias: [{ find: /^vue($|\/)/, replacement: `${fileURLToPath(new URL('../node_modules/vue', import.meta.url))}$1` }],
    },
  },
  themeConfig: {
    logo,
    siteTitle: 'Laravel JSON:API',
    nav: [
      { text: 'Guide', link: '/installation', activeMatch: '^/(?!$)' },
      { text: 'crates.io', link: 'https://crates.io/crates/laravel-jsonapi' },
      { text: 'docs.rs', link: 'https://docs.rs/laravel-jsonapi' },
    ],
    sidebar: [
      {
        text: 'Getting Started',
        items: [
          { text: 'Introduction', link: '/' },
          { text: 'Installation', link: '/installation' },
          { text: 'Configuration', link: '/configuration' },
        ],
      },
      {
        text: 'The Basics',
        items: [
          { text: 'API Resources', link: '/api-resources' },
          { text: 'Schemas', link: '/schemas' },
          { text: 'Operations', link: '/operations' },
        ],
      },
      {
        text: 'JSON:API',
        items: [
          { text: 'Resources', link: '/jsonapi/resources' },
          { text: 'Relationships', link: '/jsonapi/relationships' },
          { text: 'Responses', link: '/jsonapi/responses' },
          { text: 'Pagination', link: '/jsonapi/pagination' },
          { text: 'Includes & Sparse Fieldsets', link: '/jsonapi/includes-and-fields' },
          { text: 'Requests', link: '/jsonapi/requests' },
        ],
      },
      {
        text: 'Digging Deeper',
        items: [{ text: 'Extending', link: '/extending' }],
      },
    ],
    search: {
      provider: 'local',
    },
    outline: { level: [2, 3], label: 'On this page' },
    editLink: {
      pattern: `${repository}/edit/main/docs/:path`,
      text: 'Edit this page on GitHub',
    },
    socialLinks: [{ icon: 'github', link: repository }],
    footer: {
      message: 'Released under the MIT License.',
      copyright: 'Copyright © 2026 Ryan Chandler',
    },
  },
})
