import { build } from 'esbuild'
import { readFileSync, writeFileSync } from 'node:fs'
await build({
  entryPoints: ['src/main.tsx'],
  bundle: true,
  minify: true,
  define: { 'process.env.NODE_ENV': '"production"' },
  outfile: 'dist/app.js',
})
const html = readFileSync('src/index.html', 'utf8')
  .replace('/*STYLE*/', () => readFileSync('src/style.css', 'utf8')
    .replace('/*UNBOUNDED*/', () => readFileSync('src/fonts/Unbounded-Bold.woff2').toString('base64')))
  .replace('/*APP*/', () =>
    readFileSync('dist/app.js', 'utf8').replace(/<\/script/gi, '<\\/script'),
  )
writeFileSync('dist/standalone.html', html)
writeFileSync(
  'dist/index.html',
  html.replace(/<script>[\s\S]*<\/script>/, '<script src="app.js"></script>'),
)
