/**
 * International script font fallback.
 *
 * DUBS bundles Geist / Geist Mono variable fonts for the UI and relies on the
 * operating system's installed fonts for international script fallback (CJK,
 * Arabic, Devanagari, Thai, etc.), keeping the installer lean.
 */

export function loadFontForLanguage(_lang: string | undefined | null): Promise<void> {
  return Promise.resolve();
}
