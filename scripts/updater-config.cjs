// Surcharge de configuration à passer à « tauri build --config ».
// La clé privée reste réservée au processus de signature de Tauri.
const { version } = require('../src-tauri/tauri.conf.json');
const pubkey = process.env.TAURI_SIGNING_PUBLIC_KEY?.trim();
if (!pubkey || !Buffer.from(pubkey, 'base64').toString().startsWith('untrusted comment: minisign public key')) {
  throw new Error('TAURI_SIGNING_PUBLIC_KEY doit contenir le fichier .pub généré par Tauri.');
}
if (process.env.GITHUB_REF_NAME && process.env.GITHUB_REF_NAME !== 'v' + version) {
  throw new Error('La publication signée doit être lancée sur le tag v' + version + '.');
}
console.log(JSON.stringify({
  bundle: { createUpdaterArtifacts: true },
  plugins: { updater: { pubkey, requireSignedVersion: true } },
}));
