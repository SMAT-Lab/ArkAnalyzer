const fs = require('fs');
const { Scene, buildSceneConfigFromProject } = require('../../../lib');
const { ETS_COMPILER_OPTIONS } = require('../../../lib/core/common/EtsConst');

const sdkHome = process.argv[2] || '/home/redx/OH_SDK/6.1/default';
const out = process.argv[3];
const config = buildSceneConfigFromProject('tests/resources/scene/mainModule', sdkHome);
const scene = new Scene();
scene.buildSceneFromProjectDir(config);
const ets = ETS_COMPILER_OPTIONS.ets;
fs.writeFileSync(out, JSON.stringify({
    components: ets.components,
    customComponent: ets.customComponent,
    render: ets.render,
    stylesType: ets.styles.component.type,
    stylesProperty: ets.styles.property,
    extendComponents: ets.extend.components,
    syntaxComponents: ets.syntaxComponents,
}, null, 2));
process.stdout.write(`${JSON.stringify({ components: ets.components.length, customComponent: ets.customComponent, extend: ets.extend.components.length })}\n`);
