// Render the existing component. Only the synthetic controller and the clock
// are supplied here. The production spring, GSAP, CSS and input hooks run as-is.
import React from 'react';
import {createRoot} from 'react-dom/client';
import {flushSync} from 'react-dom';
import '../../src/clinical/tokens.css';
import '../../src/clinical/clinical.css';
import '../../src/clinical/uiux.css';
import {ClinicalIsland} from '../../src/clinical/ClinicalIsland';
import {defaults, emptyQueue, emptyTimer, identityKey, versionKey} from '../../src/clinical/model';
import {MOTION_PREFERENCE_KEY} from '../../src/clinical/motionPreference';

localStorage.setItem(MOTION_PREFERENCE_KEY, 'full');
const root = createRoot(document.getElementById('root'));
const noop = () => {};
const controller = {
  setHovered: noop, setFocusWithin: noop, setReadable: noop, promote: noop,
  expand: noop, dismissPreview: noop, collapse: noop, personal: noop, openSource: noop,
};
const input = {
  enter: ['.ci-compact-button,.lab-alert', 'mouseover'],
  leave: ['.ci-compact-button,.lab-alert', 'mouseout'],
  press: ['.ci-compact-button', 'pointerdown'],
  release: ['.ci-compact-button', 'pointerup'],
  start: ['.ux-round', 'pointerdown'],
  stop: ['.ux-round', 'pointerup'],
  activities: ['.ux-utility', 'click'],
  settings: ['.ci-host', 'contextmenu'],
  details: ['.ci-secondary', 'click'],
  back: ['.ux-stack-header button', 'click'],
};

window.present = spec => {
  const {surface, timer='idle', remaining=1500000, items=[], reduced=false, panel='none', lab='idle'} = spec;
  const activity = items[0];
  const isLab = lab !== 'idle';
  const view = ['idle', 'compact'].includes(surface) ? surface : 'expanded';
  const settings = {...defaults, reduced, ...spec.settings};
  const state = {
    settings, connection:'online', panel, reduced, view, hovered:!!spec.hovered, focusWithin:false,
    reason: surface === 'alert' || lab === 'alert' ? 'preview' : 'explicit',
    queue:{...emptyQueue(), items}, displayItems:items, mutedSources:[], opened:{}, followed:{},
    selected:activity ? identityKey(activity.identity) : 'timer', selectedActivity:activity,
    stale:false, route:spec.route ?? 'idle',
    undo:spec.undo ? {key:versionKey(activity), expires:spec.wall+4000} : null,
    remaining, timer:{...emptyTimer(), status:timer, remaining, deadline:timer === 'running' ? spec.wall+remaining : null},
    lab:{
      stage:lab, privacy:!!spec.mask, loading:false, error:'', remaining:spec.left ?? 60000,
      activity:isLab ? activity : null, session:isLab ? 1 : 0, report:spec.report ?? null,
    },
  };
  const labActions = {
    setReduced:noop, touch:noop, hover:noop, load:noop, burn:noop, reveal:noop,
    read:noop, close:noop, mask:noop, protectedSession:()=>['read','burn','done'].includes(lab),
  };
  const c = {...controller, ...state, lab:{...labActions,...state.lab}};
  flushSync(() => {
    root.render(React.createElement(ClinicalIsland, {c}));
    if (spec.event) {
      const [selector,type] = input[spec.event];
      const EventClass = type.startsWith('pointer') ? PointerEvent : MouseEvent;
      document.querySelector(selector).dispatchEvent(new EventClass(type, {
        bubbles:true, cancelable:true, pointerType:'mouse', pointerId:1, button:0,
      }));
    }
  });
  const key = [surface, activity ? versionKey(activity) : 'timer', settings.privacy, settings.role, panel, state.lab.session];
  return {
    state, contentKey:JSON.stringify(key), surface, panel, timer, remaining, reduced, count:items.length,
    lab:isLab ? lab : null, activity:activity ?? null, report:state.lab.report, floating:settings.dock==='floating',
    rim:settings.backgroundDark, textScale:settings.textScale, satellite:surface==='compact' && items.length>1,
    pressed:!!spec.pressed, button:spec.button ?? null,
    shift:spec.shift ?? 0, dragging:!!spec.dragging, velocity:spec.velocity ?? 0, dismissing:!!spec.dismissing,
  };
};

// Playwright's clock controls JS timers and rAF. CSS animations and WAAPI
// additionally need their document timelines sought to the same sample time.
const starts = new WeakMap();
function seek(now) {
  for (const anim of document.getAnimations()) {
    if (!starts.has(anim)) {
      starts.set(anim, now);
      anim.pause();
    }
    const elapsed = now - starts.get(anim);
    const end = anim.effect.getComputedTiming().endTime;
    if (elapsed < end) anim.currentTime = elapsed;
    else if (anim.playState !== 'finished') anim.finish();
  }
}

window.alignFrames = () => {
  // The satellite updates its target opacity every spring frame. Advance
  // *existing* transitions before rAF retargets them to avoid a zero-time
  // restart. A second seek after layout starts any new transitions at t=0.
  requestAnimationFrame(function mark(t) {
    window.lastFrame=t;
    seek(t);
    requestAnimationFrame(mark);
  });
  return performance.now();
};

window.probe = (collectBoxes) => {
  const host = document.querySelector('.ci-host');
  // Native rendering uses a second, independent shadow window. Compare just
  // the transparent content layer on both sides, with the original native CSS.
  host.dataset.native = 'true';
  const now = performance.now();
  seek(now);
  const d = host.dataset, body = host.querySelector('.ci-content');
  const style = getComputedStyle(body);
  const matrix = new DOMMatrixReadOnly(style.transform);
  const satellite=host.querySelector('.ux-minimal');
  const satBox=satellite.getBoundingClientRect();
  const finished=host.querySelector('.ux-timer-finished');
  const burning=host.querySelector('.lab-burning');
  const digit=host.querySelector('[data-digit-moving]');
  const marquee=host.querySelector('.ux-marquee-text');
  const effects = {
    hostOpacity:+getComputedStyle(host).opacity,
    satellite:{x:satBox.x,y:satBox.y,width:satBox.width,opacity:+getComputedStyle(satellite).opacity,
      target:+satellite.style.opacity},
    finished:finished?+getComputedStyle(finished).opacity:null,
    burn:burning?getComputedStyle(burning).getPropertyValue('--lab-b'):null,
    digit:digit?getComputedStyle(digit).transform:null,
    marquee:marquee?getComputedStyle(marquee).transform:null,
  };
  const boxes = collectBoxes ? [...body.querySelectorAll('*')].map(node => {
    const {x,y,width,height} = node.getBoundingClientRect();
    const css = getComputedStyle(node);
    return {element:node.localName, class:node.getAttribute('class'), x,y,width,height,
      text:node.childElementCount ? undefined : node.textContent, font:css.font, color:css.color};
  }) : undefined;
  return {
    now, raf:window.lastFrame, width:+d.currentWidth, height:+d.currentHeight, velocityX:+d.velocityX, velocityY:+d.velocityY,
    reduced:d.effectiveReduced==='true', target:d.targetSurface, presented:d.surface,
    peek:d.peek==='true', neck:d.neck==='true', dock:d.dock, phase:d.motionPhase,
    opacity:Number(style.opacity), scale:matrix.a, y:matrix.f, filter:style.filter,
    mode:host.parentElement.dataset.motion, reason:host.parentElement.dataset.motionReason,
    x:host.getBoundingClientRect().x, top:host.getBoundingClientRect().y, boxes, effects,
  };
};
