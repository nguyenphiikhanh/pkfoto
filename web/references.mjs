// Compute weighted channel moments from an sRGB thumbnail. Ignore transparent pixels.
export function profile(bytes) {
  const sum = [0, 0, 0],
    squares = [0, 0, 0];
  let weight = 0;
  for (let i = 0; i < bytes.length; i += 4) {
    const alpha = bytes[i + 3] / 255;
    weight += alpha;
    for (let c = 0; c < 3; c++) {
      sum[c] += bytes[i + c] * alpha;
      squares[c] += bytes[i + c] ** 2 * alpha;
    }
  }
  if (!weight) throw Error("Empty reference");
  return sum.map((s, i) => {
    const mean = s / weight;
    return [
      Math.round(mean),
      Math.round(Math.sqrt(Math.max(0, squares[i] / weight - mean ** 2))),
    ];
  });
}

// Limit gain on flat channels and mix back some of the original color.
export function matchCurve({ source, target }) {
  return source.map(([mean, sd], c) => {
    const [goal, spread] = target[c];
    const gain = sd < 1 ? 1 : Math.min(1.8, Math.max(0.55, spread / sd));
    return Array.from({ length: 256 }, (_, i) =>
      Math.max(
        0,
        Math.min(255, Math.round(0.25 * i + 0.75 * ((i - mean) * gain + goal))),
      ),
    );
  });
}

let database;
async function transaction(action) {
  database ??= new Promise((resolve, reject) => {
    const request = indexedDB.open("pk-color-library", 1);
    request.onupgradeneeded = () =>
      request.result.createObjectStore("references", {
        keyPath: "id",
        autoIncrement: true,
      });
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  const db = await database;
  return new Promise((resolve, reject) => {
    const tx = db.transaction("references", "readwrite");
    const request = action(tx.objectStore("references"));
    tx.oncomplete = () => resolve(request.result);
    tx.onabort = () => reject(tx.error);
  });
}

export const library = {
  list: () => transaction((store) => store.getAll()),
  save: (item) => transaction((store) => store.add(item)),
  remove: (id) => transaction((store) => store.delete(id)),
};
