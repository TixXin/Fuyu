const DEV_SERVICES = new Set(["_expo._tcp"]);

function stripDevBonjour(infoPlist) {
  const services = infoPlist.NSBonjourServices;
  if (Array.isArray(services)) infoPlist.NSBonjourServices = services.filter((service) => !DEV_SERVICES.has(String(service).toLowerCase().replace(/\.$/, "")));
  return infoPlist;
}

module.exports = function withStoreBonjour(config) {
  const { withInfoPlist } = require("expo/config-plugins");
  return withInfoPlist(config, (mod) => {
    stripDevBonjour(mod.modResults);
    return mod;
  });
};

module.exports.stripDevBonjour = stripDevBonjour;
