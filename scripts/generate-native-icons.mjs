// Developer-only asset export. Inputs are the pinned Lucide vector library,
// the source icon shape and the SVG rings. No pages or regression inputs.
// Normal Rust builds use the checked-in asset and never launch a browser.
import {chromium} from '@playwright/test';
import React from 'react';
import {renderToStaticMarkup} from 'react-dom/server';
import * as lucide from 'lucide-react';
import {writeFileSync,readFileSync,mkdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {exportIconPhases} from './generate-native-icon-phases.mjs';

const assets = new URL('../native-island/assets/',import.meta.url);
const families = Object.keys(JSON.parse(readFileSync(new URL('../native-island/src/icons.json',import.meta.url),'utf8')));
const colors = ['ff9f0aff','ff453aff','ffd60aff','0a84ffff','30d158ff','8e8e93ff'];
const white='ffffffff', muted='ebebf599';
const tiles=[];
function add(name,sizes,inks,stroke=1.75) {
  const component=lucide[name.replace(/(^|-)([a-z])/g,(_,prefix,c)=>c.toUpperCase())];
  assert.ok(component && families.includes(name),name);
  for(const size of sizes)for(const color of inks){
    // Export individual transparent icons. No labels, backplates or UI frames.
    const svg=renderToStaticMarkup(React.createElement(component,{size,color:'#'+color,strokeWidth:stroke}));
    tiles.push({name,size,color,stroke,svg});
  }
}
for (const name of ['heart-pulse','flask-conical','file-heart','wallet','clipboard-list','phone-forwarded',
  'file-warning','test-tube-diagonal','droplets','pill','scan-line','truck','messages-square','stethoscope','timer']){
  add(name,[16,20,24,28],colors);
  add(name,[16,20],[white]);
}
add('activity',[16],[white]);
add('flask-conical',[12,24],[white]);
add('check',[22],['30d158ff'],2);
add('flame',[15],['ff8179ff'],2);
add('eye-off',[16,24],[white,muted]);
add('eye-off',[22],[white],2);
add('arrow-right',[18],[muted],2);
add('arrow-up-right',[15],[white],2);
add('arrow-up-right',[16],['000000ff']);
for(const name of ['play','pause'])add(name,[20],[white]);
for(const name of ['bookmark','bookmark-check','square'])add(name,[18],[white]);
for(const name of ['arrow-left','chevron-right','wifi-off'])add(name,[16],[white]);
add('chevron-down',[12],[muted]);
// Keep the X and ellipsis as separate vector primitives: their strokes
// overlap and blend directly into a changing control background.

let marks,largeTimer;
const browser=await chromium.launch({channel:'chrome',headless:true});
try{
  const page=await browser.newPage({offline:true});
  // The fixed-size source marks in uiux.css have a fourth-power corner.
  // Compose the mark in a single transparent SVG to retain the rounding of
  // each coloured path over the card surface. Keep the bare glyphs too.
  marks=tiles.filter(t=>colors.includes(t.color) && [24,28].includes(t.size)
    && t.name!=='timer').map(t=>{
    const size=t.size===24?44:52;
    const inset=(size-t.size)/2;
    const icon=t.svg.replace('<svg ',`<svg x="${inset}" y="${inset}" `);
    const svg=`<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${size} ${size}">
      <foreignObject width="${size}" height="${size}"><div xmlns="http://www.w3.org/1999/xhtml"
        style="width:100%;height:100%;background:#1c1c1e;border-radius:22.37%;corner-shape:squircle"></div></foreignObject>
      ${icon}</svg>`;
    return {...t,size,svg,background:svg.replace(icon,''),icon:t.svg,pad:inset};
  });
  async function pack(variants,asset) {
    const {png,metadata}=await page.evaluate(async({tiles,width,white})=>{
      // Overlapping strokes on gradients, filled cards and primary buttons
      // blend with the actual background after each SVG element. Preserve
      // these layers in the atlas instead of rounding the crossings twice.
      const sprites=[],metadata=[];
      let x=0,y=0,h=0;
      for(const {name,size,stroke,color,svg} of tiles.sort((a,b)=>a.size-b.size)){
        let elements=[svg];
        if ((color===white && ['flask-conical','heart-pulse'].includes(name))
            || (name==='eye-off' && size===22) || name==='arrow-up-right') {
          const root=new DOMParser().parseFromString(svg,'image/svg+xml').documentElement;
          elements=Array.from(root.children,child=>{
            const layer=root.cloneNode(false);
            layer.appendChild(child.cloneNode(true));
            return new XMLSerializer().serializeToString(layer);
          });
        }
        const layers=[];
        for (const element of elements) {
          if(x+size>width){x=0;y+=h+1;h=0;}
          layers.push([x,y]);
          sprites.push({svg:element,x,y});
          h=Math.max(h,size);x+=size+1;
        }
        metadata.push([name,size,Number.parseInt(color,16),stroke*4,layers]);
      }
      const surface=document.createElement('canvas');
      surface.width=width;
      surface.height=y+h;
      const ctx=surface.getContext('2d');
      for(const {svg,x,y} of sprites){
        const image=new Image();
        image.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);
        await image.decode();
        ctx.drawImage(image,x,y);
      }
      return {png:surface.toDataURL('image/png').split(',')[1],metadata};
    },{tiles:variants,width:512,white});
    mkdirSync(assets,{recursive:true});
    writeFileSync(new URL(asset+'.png',assets),Buffer.from(png,'base64'));
    writeFileSync(new URL(asset+'.json',assets),'[\n'+metadata.map(v=>'  '+JSON.stringify(v)).join(',\n')+'\n]\n');
    console.log(fileURLToPath(assets),variants.length,asset,'variants, Chrome',browser.version());
  }
  await pack(tiles,'lucide');
  await pack(marks,'source-marks');

  // The undivided ring is a single static icon. Partial arcs, different
  // accents, DPI changes and animated scaling stay in the Rust path renderer.
  // Geometry from ClinicalIsland.Ring and LabScene's countdown SVG.
  for (const {name,sizes,box,r,line,track,ink,dash} of [
    {name:'timer',sizes:[24,52],box:44,r:18,line:2.5,track:0.18,ink:'#ff9f0a',dash:36*Math.PI},
    {name:'countdown',sizes:[36],box:36,r:15,line:3,track:0.16,ink:'#ffffff',dash:94.2},
    {name:'warning',sizes:[36],box:36,r:15,line:3,track:0.16,ink:'#ff9f0a',dash:94.2},
  ]) {
    const center=box/2;
    for (const size of sizes) {
      const svg=`<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}"
        viewBox="0 0 ${box} ${box}" fill="none" stroke-linecap="round" stroke-width="${line}">
        <g transform="rotate(-90 ${center} ${center})">
          <circle cx="${center}" cy="${center}" r="${r}" stroke="rgba(255,255,255,${track})"/>
          <circle cx="${center}" cy="${center}" r="${r}" stroke="${ink}" stroke-dasharray="${dash}"/>
        </g></svg>`;
      if(name==='timer' && size===52)largeTimer=svg;
      const data=await page.evaluate(async({size,svg})=>{
        const canvas=document.createElement('canvas');
        canvas.width=canvas.height=size;
        const vector=new Image();
        vector.src='data:image/svg+xml;charset=utf-8,'+encodeURIComponent(svg);
        await vector.decode();
        canvas.getContext('2d').drawImage(vector,0,0);
        return canvas.toDataURL().split(',')[1];
      },{size,svg});
      writeFileSync(new URL(`${name}-ring-${size}.png`,assets),Buffer.from(data,'base64'));
    }
  }
} finally {await browser.close();}
assert.ok(largeTimer);
await exportIconPhases(assets,marks,tiles,largeTimer);

