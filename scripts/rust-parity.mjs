// node scripts/rust-parity.mjs capture <new directory> [track ...]
// node scripts/rust-parity.mjs compare <capture directory> <QA exe> [--renderer=gpu|cpu] [--effects=standard|classic|liquid] [track ...]
// node scripts/rust-parity.mjs scope <capture directory> <run-id>
// node scripts/rust-parity.mjs viewer <capture directory> <run-id>
// node scripts/rust-parity.mjs review <capture directory> <run-id>
import {resolve} from 'node:path';
import {tracks} from './rust-parity/tracks.mjs';

const [command,path,...args] = process.argv.slice(2);
const exe = command==='compare' && args.shift();
if(exe && args[0]?.startsWith('--renderer=')) {
  const renderer = args.shift().slice('--renderer='.length);
  if(!['cpu','gpu'].includes(renderer))throw Error('Expected cpu or gpu');
  process.env.SAMEWAVE_PARITY_RENDERER=renderer;
}
if(exe && args[0]?.startsWith('--effects=')) {
  const effects = args.shift().slice('--effects='.length);
  if(!['standard','liquid','classic'].includes(effects))throw Error('Expected standard, liquid or classic');
  process.env.SAMEWAVE_PARITY_EFFECTS=effects;
}
const run = ['scope','viewer','review'].includes(command) && args.shift();
const names = args.length ? args : Object.keys(tracks);
if (!path || !names.every(name=>Object.hasOwn(tracks,name))) {
  throw Error('Expected output directory and optional track names from '+Object.keys(tracks).join(', '));
}
if (command==='capture') {
  const {capture} = await import('./rust-parity/capture.mjs');
  await capture(resolve(path),names);
} else if (command==='compare' && exe) {
  const {compare} = await import('./rust-parity/compare.mjs');
  await compare(resolve(path),resolve(exe),args);
} else if (command==='scope' && run) {
  const {reportScope} = await import('./rust-parity/scope.mjs');
  reportScope(resolve(path),run);
} else if (command==='viewer' && run) {
  const {viewer} = await import('./rust-parity/viewer.mjs');
  viewer(resolve(path),run);
} else if (command==='review' && run) {
  const {review} = await import('./rust-parity/review.mjs');
  await review(resolve(path),run);
} else throw Error('Expected capture <new directory>, compare <capture directory> <QA exe> or scope|viewer|review <capture directory> <run-id>');
