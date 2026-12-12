"use strict";

const inTime = 520;
const outTime = 280;
const rest = 0.8;
const restOpacity = 0.92;

function isNotification(w) {
    return w.notification || w.criticalNotification;
}

// Scaling is centered, so the translation keeps the top edge pinned.
// Both use one curve, so the edge stays put at every step.
// The popup stays at the rest scale after the animation, so it takes less room.
function squash(w, sx, sy, time, curve, reverse) {
    const off = -w.height * (1 - sy) / 2;
    const a = { x: sx, y: sy, t: off, o: 0 };
    const b = { x: rest, y: rest, t: -w.height * (1 - rest) / 2, o: restOpacity };
    const [from, to] = reverse ? [b, a] : [a, b];
    return animate({
        window: w,
        duration: time,
        curve: curve,
        animations: [
            { type: Effect.Scale, from: { value1: from.x, value2: from.y }, to: { value1: to.x, value2: to.y } },
            { type: Effect.Translation, from: { value1: 0, value2: from.t }, to: { value1: 0, value2: to.t } },
            { type: Effect.Opacity, curve: QEasingCurve.OutCubic, from: from.o, to: to.o },
        ],
    });
}

effects.windowAdded.connect(function (w) {
    if (!isNotification(w) || !w.visible || !effect.grab(w, Effect.WindowAddedGrabRole)) {
        return;
    }
    w.dropIn = squash(w, 0.35, 0.02, inTime, QEasingCurve.OutBack, false);
});

effects.windowClosed.connect(function (w) {
    if (!isNotification(w) || !w.visible || !effect.grab(w, Effect.WindowClosedGrabRole)) {
        return;
    }
    if (w.dropIn) {
        cancel(w.dropIn);
        delete w.dropIn;
    }
    squash(w, 0.5, 0.02, outTime, QEasingCurve.InBack, true);
});
