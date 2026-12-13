import {createHash,createPrivateKey,createPublicKey,sign} from 'node:crypto';
import {existsSync,readFileSync,writeFileSync} from 'node:fs';
import {execFileSync} from 'node:child_process';
import {join} from 'node:path';

const MAX_EXECUTABLE_BYTES=150*1024*1024;
const ci=process.env.GITHUB_ACTIONS==='true'||process.env.CI==='true';
const packaging=process.argv[2]==='package';
const pub='io0U/Y99lfnLmqQSrwyc9R/8W8Ef24GKlGDlYIrpVms=';
const release='src-tauri/target/release';
if(!packaging&&(process.argv[2]!=='sign'||ci))throw Error('Signing requires a local checkout');
if(packaging&&process.platform!=='win32'){
  execFileSync('cargo',['tauri','build',...process.argv.slice(3)],{stdio:'inherit'});
  process.exit(0);
}

const args=process.argv.slice(3);
const ignoreVersion=!packaging&&args.includes('--ignore-version');
const paths=args.filter(arg=>arg!=='--ignore-version');
if(!packaging&&(paths.length>1||paths.some(arg=>arg.startsWith('--'))))
  throw Error('Usage: npm run sign -- [directory] [--ignore-version]');
const dir=packaging?release:paths[0]||release;
const output=join(dir,'version.json');
const original=packaging?null:JSON.parse(readFileSync(output));
const {version}=ignoreVersion?original:JSON.parse(readFileSync('src-tauri/tauri.conf.json'));
if(!ignoreVersion){
  const cargo=readFileSync('src-tauri/Cargo.toml','utf8').match(/^version = "([^"]+)"/m)?.[1];
  if(!/^\d+\.\d+\.\d+$/.test(version)||cargo!==version||
     (process.env.GITHUB_REF_TYPE==='tag'&&process.env.GITHUB_REF_NAME!=='v'+version))
    throw Error('Tag, Cargo and Tauri versions must agree');
}

if(packaging){
  execFileSync('cargo',['tauri','build',...process.argv.slice(3)],{
    stdio:'inherit',env:{...process.env,FURUSCOPE_UPDATE_PUBLIC_KEY:pub}
  });
}
const bytes=readFileSync(join(dir,'furuscope.exe'));
const size=bytes.length;
if(!size||size>MAX_EXECUTABLE_BYTES||!bytes.includes(pub))throw Error('Unexpected executable or update public key');
const sha256=createHash('sha256').update(bytes).digest('hex');
const manifest={version,size,sha256};
if(!packaging){
  if((!ignoreVersion&&original.version!==version)||original.size!==size||original.sha256!==sha256)
    throw Error('Artifact mismatch. Check out the matching release and verify the downloaded files.');
}
if(!ci&&(!packaging||existsSync('update-key.pem'))){
  const key=createPrivateKey(readFileSync('update-key.pem'));
  if(key.asymmetricKeyType!=='ed25519'||Buffer.from(createPublicKey(key).export({format:'jwk'}).x,'base64url').toString('base64')!==pub)
    throw Error('Update key mismatch');
  const message=['furuscope-windows-x64',version,size,sha256].join('\n');
  manifest.signature=sign(null,Buffer.from(message),key).toString('base64');
}
writeFileSync(output,JSON.stringify(manifest)+'\n');
console.log((manifest.signature?'Signed ':'Unsigned ')+output+' for '+version);
if(packaging){
  execFileSync('powershell.exe',['-NoProfile','-NonInteractive','-File','scripts/package-msix.ps1'],{stdio:'inherit'});
}
