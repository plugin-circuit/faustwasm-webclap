// A patch as a plugin module, for the tests of the refactor's suite (lifecycle, native): faustwasm and the adapter
// loaded once, a patch compiled as the build compiles it. (test/plugin.test.ts keeps its own, older setup.)
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { faustParts } from '../src/compile.js';
import { pluginModule, type PluginInfo } from '../src/plugin.js';

let loaded: Promise<{ fw: any; compiler: any; adapter: Uint8Array; adapterSingle: Uint8Array }> | null = null;

/** faustwasm, its compiler and both adapters (`adapter` the double one), loaded once. */
export function faustTools() {
  return (loaded ??= (async () => {
    const dir = path.dirname(createRequire(import.meta.url).resolve('@grame/faustwasm/package.json'));
    const fw = await import(pathToFileURL(path.join(dir, 'dist/esm/index.js')).href);
    const compiler = new fw.FaustCompiler(new fw.LibFaust(await fw.instantiateFaustModuleFromFile(path.join(dir, 'libfaust-wasm/libfaust-wasm.js'))));
    const crate = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'adapter');
    // (read from deps: the copy beside it cargo may take away and write again on every build, a fresh one too - macOS -,
    // while another test file reads it)
    execFileSync('cargo', ['build', '--release'], { cwd: crate, stdio: 'pipe' });
    const adapter = new Uint8Array(readFileSync(path.join(crate, 'target', 'wasm32-unknown-unknown', 'release', 'deps', 'faustwasm_webclap.wasm')));
    execFileSync('cargo', ['build', '--release', '--features', 'single', '--target-dir', path.join('target', 'single')], { cwd: crate, stdio: 'pipe' });
    const adapterSingle = new Uint8Array(readFileSync(path.join(crate, 'target', 'single', 'wasm32-unknown-unknown', 'release', 'deps', 'faustwasm_webclap.wasm')));
    return { fw, compiler, adapter, adapterSingle };
  })());
}

/** The precisions a plugin is built in: single (Faust's default) and double (-double). */
export const PRECISIONS = ['single', 'double'] as const;
export type Precision = (typeof PRECISIONS)[number];

/** `source` as a plugin module with the id `id`: an instrument with `voices`, else an effect; in `precision`. */
export async function moduleOf(source: string, id: string, voices = 0, precision: Precision = 'double', more: Partial<PluginInfo> = {}): Promise<Uint8Array<ArrayBuffer>> {
  const { fw, compiler, adapter, adapterSingle } = await faustTools();
  const parts = await faustParts(fw, compiler, source, { voices, args: precision === 'double' ? '-ftz 2 -double' : '-ftz 2' });
  return pluginModule(precision === 'double' ? adapter : adapterSingle, parts.faust, parts.effect, { id, name: id.split('.').pop()!, vendor: 'Example', version: '1.0.0', ...(voices ? { voices } : {}), ...more }, []);
}
