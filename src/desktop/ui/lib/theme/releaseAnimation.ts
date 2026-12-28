const canLeaveTimeline = typeof Animation !== "undefined" && Boolean(Object.getOwnPropertyDescriptor(Animation.prototype, "timeline")?.set);

export function releaseAnimation(animation: Animation) {
  animation.cancel();
  animation.effect = null;
  if (canLeaveTimeline) animation.timeline = null;
}

export function releaseWhenDone(animation: Animation): Animation {
  const release = () => releaseAnimation(animation);
  void animation.finished.then(release, release);
  return animation;
}
