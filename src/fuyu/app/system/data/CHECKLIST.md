# data 组：行为清单

出处 `docs/architecture/rust-rewrite/system-capabilities.md`。勾上的有测试。

- [x] 查询分页回，正好没有行也回一页列名
- [x] 事务全做或全不做；只有提交了才发“哪张表哪几行变了”，不带 `WHERE` 的删除也报得出行
- [x] 坏掉的库回 `damaged`，原文件不动；调用方要求时改名留底再建新的
- [x] 调用被丢掉或超时，语句中断，库还能接着用
- [x] 别的插件拿不到你的句柄；插件停用时句柄和线程一起收掉
- [x] 数据目录外的相对路径拒绝；`ATTACH` 拒绝
- [x] 相对路径只落在插件自己的数据目录；写完整路径就能开外面的库，记进流水，不改它的日志模式，也能只读打开
- [x] 链接不能带出数据目录；不能附加别的库，不能装扩展
- [ ] `WITHOUT ROWID` 的表不报变化
- [ ] 别的程序写同一个库时的变化收不到（只有自己这几个句柄的）
- [ ] Mac 上没编过

## fs

出处 `docs/architecture/rust-rewrite/system-capabilities.md` 第 3 节第 4 项。勾上的有测试。

- [x] 相对路径从插件数据文件夹起算；什么都能碰，动数据文件夹以外的（读也算）记流水
- [x] 流水分得出读、写、删（记成 `read 路径`、`write 路径`、`delete 路径`）：`read`、`list`、`stat`、`watch` 算读；`write`、`append`、`create_dir`、`rename` 的目标算写；`remove`、`trash`、`rename` 的来源算删；把外面的东西挪进数据文件夹另记一条读
- [x] `write` 先写临时文件再换名，被别的程序占着时等 50、100、150 毫秒再试；链接不写穿
- [x] 读不带编号最多给 8 MB，再大要分段或要编号
- [x] 数据文件夹以外的删除默认进回收站，彻底删要写明；回收站用不了回 `unsupported`，文件原样留着
- [x] 整个盘不移动也不删
- [x] `rename`（规格里的 `move`）默认不覆盖已有的
- [x] `stat` 一次一批，最多等 300 毫秒，分“在、没了、连不上”；卡住的盘 30 秒内不再问
- [x] 拔掉的盘算连不上，不算没了
- [x] 说得出别的用户能不能改
- [x] `watch` 说出哪个文件怎么了，合并着发；系统漏报时自己补列一遍
- [x] 改别人的文件用 `edit`，写文件和记还原单一步做完；`undo` 自己先撤。先记单子再写文件，写不成就把单子划掉
- [ ] 真回收站没跑过（测试用假的）
- [ ] 跨盘移动文件夹和链接回 `unsupported`
- [ ] `open`、`copy`、`free_space`、`find`，大文件报进度：以后
- [ ] Mac 上没编过；Mac 的 `watch` 没接 FSEvents，每秒补列一遍

## text

出处 `docs/architecture/rust-rewrite/system-capabilities.md` 第 3 节第 9 项。勾上的有测试。

- [x] `pinyin` 一次一批，回全拼和首字母；不是汉字的不进结果，`ü` 写成 `v`（旧版 `pinyin-pro` 的选项）
- [x] 一批最多 500 段，每段只读前 4000 字
- [ ] 多音字只给常用读音（“银行”拼成 yinxing）；旧版 `pinyin-pro` 按词定音
- [ ] `to_simplified`、`to_traditional`、`detect_encoding`、`decode`：以后
