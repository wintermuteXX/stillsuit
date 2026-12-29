// PixiJS writes its uniform uploads as code (`new Function`), which the installed app's security rules (the CSP in
// tauri.conf.json, no `unsafe-eval`) forbid: the room view did not start there. PixiJS has a module for that,
// @pixi/unsafe-eval, but it patches the @pixi/core it imports, while @screeps/renderer has a copy of its own inside
// (`window.PIXI`). So its upload function goes into that copy here, the same way the module does it.
// @ts-expect-error the module ships no types for this file
import { syncUniforms } from '../../../node_modules/@pixi/unsafe-eval/lib/syncUniforms.mjs';

/** Makes `PIXI` (the renderer's copy) work without `unsafe-eval`. Before the first renderer is made. */
export function withoutEval(PIXI: any) {
  Object.assign(PIXI.ShaderSystem.prototype, {
    systemCheck() {},
    syncUniforms(this: any, group: any, glProgram: any) {
      syncUniforms(group, this.shader.program.uniformData, glProgram.uniformData, group.uniforms, this.renderer);
    },
  });
}

/** Whether this page may run code from text (no in the installed app). */
export function evalAllowed(): boolean {
  try {
    return new Function('return true')() === true;
  } catch {
    return false;
  }
}
