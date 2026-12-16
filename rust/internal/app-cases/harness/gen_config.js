const fs = require('fs');
const path = require('path');
require('../../../lib');
const { getAllFiles } = require('../../../lib/utils/getAllFiles');
const { FileUtils } = require('../../../lib/utils/FileUtils');
const { SceneConfig, buildSceneConfigFromProject } = require('../../../lib/Config');

const ops = [];
const results = [];
function rec(op, result) { ops.push(op); results.push(result); }

for (const f of ['a.ts', 'b.ets', 'c.js', 'd.cpp', 'e.h', 'f.hpp', 'g.json', 'h.d.ts', 'i.d.ets', 'j.txt', 'k', '.gitignore', 'l.CC', 'm.Cpp']) {
    rec({ op: 'fileLanguage', file: f }, FileUtils.getFileLanguage(f));
}

const projectDir = path.resolve(__dirname, '../../../tests/resources/scene/mainModule');
const exts = ['.ets', '.ts', '.js', '.d.ets', '.d.ts'];
const ignore = ['node_modules', 'build-tools', 'hvigorfile.ts', 'hvigorfile.js', 'hvigor-wrapper.js', 'build', '.cxx', '.test', '.preview'];
const files = getAllFiles(projectDir, exts, ignore);
rec({ op: 'getAllFiles', dir: projectDir, exts, ignore }, files);

const config = buildSceneConfigFromProject(projectDir, undefined);
rec({ op: 'configProjectFiles', dir: projectDir }, config.getProjectFiles());
rec({ op: 'configOptions', dir: projectDir }, { exts: config.getOptions().supportFileExts, ignore: config.getOptions().ignoreFileNames, enableBuiltIn: config.getOptions().enableBuiltIn, enableMethodBodyBuild: config.getOptions().enableMethodBodyBuild, tsconfig: config.getOptions().tsconfig });
rec({ op: 'configProjectName', dir: projectDir }, config.getTargetProjectName());

const outDir = path.join(__dirname, '..', '..', 'research', 'config-golden');
fs.mkdirSync(outDir, { recursive: true });
fs.writeFileSync(path.join(outDir, 'ops.json'), JSON.stringify(ops));
fs.writeFileSync(path.join(outDir, 'golden.json'), JSON.stringify(results));
console.log('ops', ops.length, 'files', files.length, '->', outDir);