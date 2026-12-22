export const defaults = () => ({ look: 0, light: 0, contrast: 0, sat: 0 });
export function adjust(data, settings, lut) {
  const exp = 2 ** (settings.light / 50),
    contrast = 1 + settings.contrast / 100,
    saturation = 1 + settings.sat / 100;
  for (let i = 0; i < data.length; i += 4) {
    const gray = 0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2];
    for (let c = 0; c < 3; c++) {
      const value = (gray + (data[i + c] - gray) * saturation) * exp;
      const index = Math.max(
        0,
        Math.min(255, Math.round((value - 128) * contrast + 128)),
      );
      data[i + c] = lut[c][index];
    }
  }
  return data;
}
