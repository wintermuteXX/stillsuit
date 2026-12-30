// The renderer draws each player's (non-public) ramparts as one overlay sprite, cached on the stage per player. A
// changed overlay is built hidden and shown once its picture has loaded; only then is the one before destroyed.
// When the new one is destroyed first (a room change, the next change, or the terrain update), the one before is
// never destroyed and stays on screen: ramparts of rooms shown earlier sat in rock (W5N8, 2026-11-30; again
// 2026-12-07, because clearing the cache alone missed those). So overlays are found on the stage itself.

/** The rampart overlays of the renderer `renderer()` gives (none before it runs). */
export function rampartOverlays(renderer: () => any) {
  function rampartCache() {
    return renderer()?.app?.stage?.terrainObjects?.rampartsObjects as Record<string, { sprite: any; md5: string }> | undefined;
  }
  /** Rampart overlays on the stage: the renderer's SVG sprites on its effects layer. */
  function rampartSprites(): any[] {
    const effects = renderer()?.world?.layers?.effects;
    const stage = renderer()?.app?.stage;
    if (!effects || !stage) return [];
    return stage.children.filter((c: any) => c._generatedSvgTexture && c.parentLayer === effects && !c.destroyed);
  }
  function destroySprite(c: any) {
    try {
      c.destroy(true);
    } catch {}
  }
  /** On a room change: every overlay goes, and the cache with it. */
  function clear() {
    const cache = rampartCache();
    for (const c of rampartSprites()) destroySprite(c);
    if (!cache) return;
    for (const id of Object.keys(cache)) delete cache[id];
  }
  /** After an update: overlays no player's cache points at are left-overs; once no new overlay is still loading
   *  (it shows only then), they go. */
  function dropStale() {
    const current = new Set(Object.values(rampartCache() ?? {}).map((r) => r.sprite).filter(Boolean));
    if ([...current].some((c: any) => !c.visible)) return;
    for (const c of rampartSprites()) if (!current.has(c)) destroySprite(c);
  }
  return { clear, dropStale };
}
