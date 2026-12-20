const uncurry = Function.prototype.bind.bind(Function.prototype.call);

export const bindFn = uncurry(Function.prototype.bind);
export const reflectGet = Reflect.get;
export const reflectApply = Reflect.apply;
export const hasOwn = Object.hasOwn;
export const freeze = Object.freeze;
export const weakMapGet = uncurry(WeakMap.prototype.get);
export const weakMapSet = uncurry(WeakMap.prototype.set);
export const weakMapHas = uncurry(WeakMap.prototype.has);
export const weakSetHas = uncurry(WeakSet.prototype.has);
export const weakSetAdd = uncurry(WeakSet.prototype.add);
export const mapGet = uncurry(Map.prototype.get);
export const mapSet = uncurry(Map.prototype.set);
export const setHas = uncurry(Set.prototype.has);
export const startsWith = uncurry(String.prototype.startsWith);
export const includes = uncurry(String.prototype.includes);
export { uncurry };
