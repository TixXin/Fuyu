export type PluginShellOpenText = {
  heading: string;
  title: string;
  hint: string;
  registered: (extensions: string) => string;
  nothingRegistered: string;
  unsupported: string;
};

export const zhShellOpen: PluginShellOpenText = {
  heading: "系统右键与打开方式",
  title: "让插件处理系统里的文件",
  hint: "打开后，浮屿会把插件声明能处理的文件类型登记进系统的「打开方式」列表，并在右键菜单里加一项「用浮屿处理…」，点了以后由你选用哪个插件。只写当前用户的注册表，不改任何文件类型的默认程序；关掉、卸载插件或卸载浮屿时全部清掉。",
  registered: (extensions) => `已登记的文件类型：${extensions}`,
  nothingRegistered: "还没有插件声明要处理的文件类型。",
  unsupported: "macOS 上浮屿已经在访达的「打开方式」里，不用另外打开；选好文件后在右键的「打开方式」里选浮屿即可。也可以把文件直接拖到岛上。",
};

export const enShellOpen: PluginShellOpenText = {
  heading: "System context menu and Open with",
  title: "Let plugins handle files from the system",
  hint: "When on, Fuyu adds the file types plugins declare to the system Open with list and puts one \"Handle with Fuyu…\" entry in the right-click menu; you then pick the plugin. It only writes the current user's registry and never changes the default program of a file type. Turning it off, removing a plugin or uninstalling Fuyu clears every entry.",
  registered: (extensions) => `Registered file types: ${extensions}`,
  nothingRegistered: "No plugin declares a file type to handle yet.",
  unsupported: "On macOS, Fuyu is already in Finder's Open With list, so there is nothing to turn on: pick Fuyu from Open With in the right-click menu. You can also drop files on the island.",
};
