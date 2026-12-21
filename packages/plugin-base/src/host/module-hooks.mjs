import module from "node:module";

const register = module.registerHooks;

export function registerHostHooks(hooks) {
  return register.call(module, hooks);
}
