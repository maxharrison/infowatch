#!/usr/bin/env node

// Compile the PebbleKit JS TypeScript sources (src/pkjs/**/*.ts) to ES5
// CommonJS next to each source file, where the Pebble SDK's bundler picks
// them up. PebbleKit JS only runs ECMAScript 5.1, which TypeScript 7 can no
// longer emit, so SWC does the transpiling; `npm run typecheck` runs tsc.

const fs = require('fs');
const path = require('path');
const swc = require('@swc/core');

const root = path.join(__dirname, '..', 'src', 'pkjs');

/**
 * List TypeScript sources under a directory, skipping declaration files.
 *
 * @param {string} dir Directory to walk.
 * @returns {string[]} Absolute paths of .ts files.
 */
function listSources(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      return listSources(full);
    }
    return entry.name.endsWith('.ts') && !entry.name.endsWith('.d.ts') ? [full] : [];
  });
}

for (const source of listSources(root)) {
  const { code } = swc.transformFileSync(source, {
    jsc: {
      parser: { syntax: 'typescript' },
      target: 'es5',
      loose: true,
    },
    module: { type: 'commonjs', strict: true },
    sourceMaps: false,
    swcrc: false,
  });
  const output = source.replace(/\.ts$/, '.js');
  fs.writeFileSync(output, '// Generated from ' + path.basename(source) + ' by scripts/build-pkjs.js. Do not edit.\n' + code);
}
