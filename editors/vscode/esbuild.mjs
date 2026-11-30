import { context, build } from 'esbuild';

const watch = process.argv.includes('--watch');
const production = process.argv.includes('--production');

const config = {
  bundle: true,
  entryPoints: ['src/extension.ts'],
  external: ['vscode'],
  // CJS keeps the extension loadable by every supported host; the vscode
  // module is injected by the host and must stay external.
  format: 'cjs',
  logLevel: 'info',
  minify: production,
  outfile: 'dist/extension.cjs',
  platform: 'node',
  sourcemap: !production,
  target: 'node20',
};

if (watch) {
  const ctx = await context(config);
  await ctx.watch();
} else {
  await build(config);
}
