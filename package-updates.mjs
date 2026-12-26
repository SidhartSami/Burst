// Prepare the complete set of digest-bearing files for an official Windows release.
// Nothing is uploaded by this script. Publish these alongside the full installer.
import { copyFile, mkdir, readdir, stat } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';

const native = process.argv.includes('--rune');
const destination = resolve(process.argv.slice(2).find(arg => arg !== '--rune') || (native ? 'target/rune-update-assets' : 'target/update-assets'));
await mkdir(destination, {recursive:true});
if ((await readdir(destination)).length) throw Error("Choose an empty output folder to avoid mixing builds.");
const files = {
  "Burst.exe":"target/release/burst-desktop.exe",
  "native_host.exe":"target/release/native_host.exe",
  "logo.png":"assets/logo.png",
  "logo.ico":"assets/logo.ico",
  "complete.wav":"complete.wav",
};
if (!native) {
  files["ui-index.html"]="frontend/dist/index.html";
  files["ui-logo.png"]="frontend/dist/logo.png";
  const resources = await readdir('frontend/dist/assets');
  for (const suffix of ['.js','.css']) {
    if (!resources.some(name=>name.endsWith(suffix))) throw Error('Missing frontend '+suffix);
  }
  for (const name of resources) {
    if (!/^index-[a-zA-Z0-9_-]+\.(js|css)$/.test(name)) throw Error('Extend the client allowlist before publishing '+name);
    files['asset-'+name]='frontend/dist/assets/'+name;
  }
}
for (const [key,source] of Object.entries(files)) {
  const name=(native ? 'burst-rune-win-x64-' : 'burst-win-x64-')+key;
  const path=join(destination,name);
  const {size}=await stat(source);
  if (!size || size>64*1024*1024) throw Error('Invalid size for '+source);
  await copyFile(source,path);
  const hash=createHash('sha256');
  for await(const chunk of createReadStream(path)) hash.update(chunk);
  console.log(name,size,'sha256:'+hash.digest('hex'));
}
