const LONG_OPTIONS = Array.from({ length: 7 }, (_, index) => ({
  label: `方案 ${index + 1}：按模块分步迁移（批次 ${index + 1}）`,
  description: `先迁移第 ${index + 1} 批页面与对应回归测试，保留旧入口重定向并记录耗时。`,
}));

export const QUESTION_SAMPLES = {
  question: () => {
    const questions = [
      {
        question: "路由怎么迁？保留旧路由，还是全部改成内容集合？",
        header: "路由方案",
        multiSelect: false,
        allowCustom: true,
        options: [
          { label: "保留旧路由", description: "兼容已有外链，先做薄适配" },
          { label: "全部改成内容集合", description: "目录结构统一，但需要补重定向" },
        ],
      },
    ];
    return {
      kind: "question",
      agent: "claudeCode",
      sessionId: "s-ask",
      toolName: "AskUserQuestion",
      toolInput: { questions },
      questions,
      canDecide: true,
    };
  },
  "question-multi": () => {
    const questions = [
      {
        question: "默认把数据存到哪里？",
        header: "存储",
        multiSelect: false,
        allowCustom: true,
        options: [
          { label: "SQLite 本地库", description: "零配置，适合单机" },
          { label: "PostgreSQL", description: "适合多人共享" },
        ],
      },
      {
        question: "提交前需要自动跑哪些检查？",
        header: "检查项",
        multiSelect: true,
        allowCustom: false,
        options: [
          { label: "类型检查", description: "检查全部文件类型" },
          { label: "单元测试", description: "运行核心逻辑测试" },
          { label: "样式与文案检查", description: "核对双语与主题色" },
        ],
      },
      {
        question: "还有其他需要注意的约束吗？",
        header: "补充",
        multiSelect: false,
        allowCustom: true,
        options: [],
      },
    ];
    return {
      kind: "question",
      agent: "opencode",
      sessionId: "s-ask",
      toolName: "AskUserQuestion",
      toolInput: { questions },
      questions,
      canDecide: true,
    };
  },
  "question-multiselect": () => {
    const questions = [
      {
        question: "要顺便生成哪些平台的安装包？",
        header: "打包目标",
        multiSelect: true,
        allowCustom: false,
        options: [
          { label: "Windows x64", description: "NSIS 安装包" },
          { label: "macOS Apple Silicon", description: "通用 DMG" },
          { label: "Linux AppImage", description: "便携包" },
        ],
      },
    ];
    return {
      kind: "question",
      agent: "mimo",
      sessionId: "s-ask",
      toolName: "AskUserQuestion",
      toolInput: { questions },
      questions,
      canDecide: true,
    };
  },
  "question-long": () => {
    const questions = [
      {
        question: "这次重构涉及七个子模块，每个模块都有不同的回归风险与发布窗口，请选择你希望先落地的迁移策略：",
        header: "迁移策略",
        multiSelect: false,
        allowCustom: true,
        options: LONG_OPTIONS,
      },
    ];
    return {
      kind: "question",
      agent: "zcode",
      sessionId: "s-ask",
      toolName: "AskUserQuestion",
      toolInput: { questions },
      questions,
      canDecide: true,
    };
  },
  "question-hidden": () => {
    const questions = [
      {
        question: "确认发布到哪个环境？",
        header: "环境\u200b选择",
        multiSelect: false,
        allowCustom: false,
        options: [
          { label: "预发环境", description: "仅内部测试可见" },
          { label: "生产\u200b环境\u202e", description: "直接对全部用户生效\u200c" },
        ],
      },
    ];
    return {
      kind: "question",
      agent: "claudeCode",
      sessionId: "s-ask",
      toolName: "AskUserQuestion",
      toolInput: { questions },
      questions,
      canDecide: true,
    };
  },
  "question-legacy": () => ({
    kind: "question",
    agent: "codex",
    sessionId: "s-ask",
    toolName: "AskUserQuestion",
    toolInput: {
      questions: [
        {
          question: "路由怎么迁？保留旧路由，还是全部改成内容集合？",
          options: [{ label: "保留旧路由" }, { label: "全部改成内容集合" }],
        },
      ],
    },
    canDecide: false,
  }),
};
