import fixtures from '../../shared/source-contract.json' with {type:'json'};
import {labFixture} from '../../server/lab-fixtures.mjs';

const item = name => fixtures.find(x=>x.name===name).snapshot.activities[0];
const a = item('S02-0'), b = item('S03-0'), routine = item('S04-0'), labItem = item('report-baseline');
const report = labFixture(labItem.identity,labItem.version);
const idle = {surface:'idle'};
const rich = {surface:'rich'};
const running = {timer:'running',remaining:1499000};
const compact = {surface:'compact',...running};
const lab = (stage,extra={}) => ({
  items:[labItem], lab:stage, surface:stage==='burn' ? 'lab-read' : 'lab-'+stage,
  report:['sum','read','burn'].includes(stage) ? report : null, ...extra,
});
const step = (name, spec, ms=960) => ({name, spec, ms});
const minimal = {surface:'compact',items:[a,b]};
const activity = {surface:'rich',items:[a,b]};
const swipe = {surface:'alert',items:[routine]};
const stack = {surface:'stack',items:[a,b]};

// Each track boots a new controller + Motion so a failing sequence can be
// reproduced without sharing state, timing or animation history with the rest.
export const tracks = {
  timer:[
    step('idle',idle,0),
    step('expand',rich),
    step('button-down',{...rich,event:'start',button:'start'},128),
    step('button-up',{...rich,event:'stop',timer:'running'},320),
    step('roll',{...rich,...running},240),
    step('compact',compact,1120),
    step('peek',{...compact,event:'enter',hovered:true},592),
    step('press',{...compact,hovered:true,event:'press',pressed:true},160),
    step('release',{...compact,hovered:true,event:'release'},320),
    step('leave',{...compact,event:'leave'},640),
    step('collapse',idle,1200),
  ],
  activity:[
    step('idle',idle,0),
    step('alert',{surface:'alert',items:[a]}),
    step('details',{surface:'rich',items:[a]}),
    step('badge',{surface:'compact',items:[a]},1200),
    step('split',minimal,640),
    step('join',{surface:'compact',items:[a]},640),
    step('same-size',{surface:'compact',items:[b]},480),
    step('marquee',{surface:'compact',items:[item('S08-0')],settings:{compactText:true,textScale:1.25}},3456),
  ],
  stack:[
    step('rich',activity,0),
    step('tray',{...stack,panel:'activities',event:'activities'}),
    step('back',{...activity,event:'back'},1200),
    step('details',{...stack,panel:'details',event:'details'}),
    step('failed',{...stack,panel:'details',route:'failed'},160),
    step('settings',{...stack,panel:'settings',event:'settings'},480),
  ],
  dock:[
    step('idle',idle,0),
    step('floating',{...idle,settings:{dock:'floating'}},720),
    step('rim',{...idle,settings:{dock:'floating',backgroundDark:true}},0),
    step('enlarged',{...rich,settings:{textScale:2.25,backgroundDark:true}},1200),
    step('normal',rich,1200),
  ],
  reverse:[
    step('idle',idle,0),
    step('expand',rich,112),
    step('reverse',idle,96),
    step('resume',rich),
    step('finished',{...rich,timer:'running',remaining:0},1248),
  ],
  lab:[
    step('idle',idle,0),
    step('alert',lab('alert')),
    step('peek',lab('alert',{hovered:true,event:'enter'}),592),
    step('leave',lab('alert',{event:'leave'}),640),
    step('summary',lab('sum')),
    step('read',lab('read'),1760),
    step('warning',lab('read',{left:9000}),144),
    step('mask',lab('read',{mask:true,left:9000}),32),
    step('reveal',lab('read',{left:9000}),160),
    step('burn',lab('burn',{left:0}),1100),
    step('done',lab('done',{left:0}),1700),
    step('collapse',{surface:'compact',items:[labItem]},1200),
  ],
  reduced:[
    step('idle',idle,0),
    step('expand',rich,224),
    step('compact',compact,224),
    step('split',minimal,224),
    step('summary',lab('sum'),224),
    step('read',lab('read'),224),
    step('burn',lab('burn',{left:0}),50),
    step('done',lab('done',{left:0}),224),
    step('collapse',idle,224),
  ].map(({name,spec,ms})=>step(name,{...spec,reduced:true},ms)),
  swipe:[
    step('alert',swipe,0),
    step('down',{...swipe,pointer:'down'},16),
    step('drag',{...swipe,pointer:24,shift:24,dragging:true,velocity:1.5},144),
    step('return',{...swipe,pointer:'up'},720),
    step('again',{...swipe,pointer:'down'},16),
    step('pull',{...swipe,pointer:80,shift:80,dragging:true,velocity:5},48),
    step('dismiss',{...swipe,pointer:'up',shift:128,dismissing:true,velocity:5},200),
    step('undo',{...idle,items:[routine],undo:true},1200),
  ],
};
