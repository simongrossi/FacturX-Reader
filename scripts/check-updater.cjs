// Chaque job de tauri-action complète latest.json. Vérifier le résultat final
// et détecter notamment une signature produite avec une autre clé (simple
// avertissement de la CLI). Le client Tauri vérifie la signature du paquet.
const fs = require('node:fs');
const assert = require('node:assert/strict');
const release = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const manifest = JSON.parse(fs.readFileSync(process.argv[3], 'utf8'));
assert.equal(release.tag_name, 'v' + manifest.version, 'Version du manifeste incorrecte');

function keyId(encoded) {
  // Minisign encode sur la deuxième ligne 2 octets d’algorithme puis 8 d’identifiant.
  const line = Buffer.from(encoded, 'base64').toString().split('\n')[1];
  const id = Buffer.from(line, 'base64').subarray(2, 10);
  assert.equal(id.length, 8, 'Identifiant de clé illisible');
  return id;
}

const expectedKey = keyId(process.env.TAURI_SIGNING_PUBLIC_KEY);
for (const [platform, suffix] of Object.entries({
  'darwin-aarch64-app': '.app.tar.gz',
  'darwin-x86_64-app': '.app.tar.gz',
  'windows-x86_64-msi': '.msi',
  'windows-x86_64-nsis': '-setup.exe',
  'linux-x86_64-appimage': '.AppImage',
  'linux-x86_64-deb': '.deb',
  'linux-x86_64-rpm': '.rpm',
})) {
  const entry = manifest.platforms[platform];
  assert(entry?.signature, 'Signature absente pour ' + platform);
  assert.deepEqual(keyId(entry.signature), expectedKey, 'Clé de signature incorrecte pour ' + platform);
  const asset = release.assets.find(a => a.url === entry.url);
  assert(asset?.name.endsWith(suffix) && asset.size > 0, 'Paquet incorrect pour ' + platform);
}
