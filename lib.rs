//! View Model: braço pequeno segurando o item, mais à frente, com animação por tipo de item.
use std::collections::HashMap;
use std::sync::OnceLock;

use mod_api::{
    ClientHost, ClientSetupEvent, Flow, Hand, Hooks, ItemKey, ModelPart, Registrar,
    RegistrationContext, RenderHandEvent, SettingSpec,
};

#[derive(Clone, Copy)]
enum Kind { Sword, Pickaxe, Axe, Shovel, Hoe, Stab, Mace, Other }

fn kind_of(path: &str) -> Kind {
    if path.ends_with("_sword") { Kind::Sword }
    else if path.ends_with("_pickaxe") { Kind::Pickaxe }
    else if path.ends_with("_axe") { Kind::Axe }
    else if path.ends_with("_shovel") { Kind::Shovel }
    else if path.ends_with("_hoe") { Kind::Hoe }
    else if path.ends_with("_spear") || path == "trident" { Kind::Stab }
    else if path == "mace" { Kind::Mace }
    else { Kind::Other }
}

/// Deslocamento e giro extras no golpe; `p` vai de 0 a 1 e volta.
fn animation(kind: Kind, s: f32) -> ([f32; 3], [f32; 3]) {
    let p = (s.clamp(0.0, 1.0).sqrt() * std::f32::consts::PI).sin();
    let (t, r): ([f32; 3], [f32; 3]) = match kind {
        Kind::Sword => ([-0.18, 0.04, -0.08], [-12.0, 18.0, 35.0]),   // corte na diagonal
        Kind::Pickaxe => ([-0.04, 0.02, -0.12], [-35.0, 4.0, 6.0]),   // picada
        Kind::Axe => ([-0.12, 0.10, -0.10], [-45.0, 10.0, 22.0]),     // machadada
        Kind::Shovel => ([-0.03, -0.14, -0.22], [-22.0, 0.0, 0.0]),   // cava
        Kind::Hoe => ([0.0, -0.06, 0.16], [-25.0, 0.0, 8.0]),         // puxa a terra
        Kind::Stab => ([-0.08, 0.02, -0.40], [-8.0, 4.0, 0.0]),       // estocada
        Kind::Mace => ([-0.10, 0.16, -0.14], [-60.0, 6.0, 14.0]),     // pancada pesada
        Kind::Other => ([-0.03, 0.0, -0.08], [-10.0, 4.0, 4.0]),
    };
    (t.map(|v| v * p), r.map(|v| v * p))
}

/// Rx * Ry * Rz aplicado a um vetor (graus).
fn rotate(v: [f32; 3], r: [f32; 3]) -> [f32; 3] {
    let turn = |mut v: [f32; 3], deg: f32, i: usize, j: usize| {
        let (s, c) = deg.to_radians().sin_cos();
        let (a, b) = (v[i], v[j]);
        v[i] = a * c - b * s;
        v[j] = a * s + b * c;
        v
    };
    let v = turn(v, r[2], 0, 1);
    let v = turn(v, r[1], 2, 0);
    turn(v, r[0], 1, 2)
}

#[derive(Default)]
pub struct Mod {
    kinds: OnceLock<HashMap<ItemKey, Kind>>,
    arms: OnceLock<[Option<ModelPart>; 2]>, // [normal, slim]
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for s in [
            SettingSpec::toggle("enabled", "Ligado", true),
            SettingSpec::toggle("animations", "Animações", true),
            SettingSpec::toggle("arm", "Mostrar braço segurando", true),
            SettingSpec::range("size", "Tamanho", 0.3, 1.2, 0.05, 0.65),
            SettingSpec::range("forward", "Para frente", -0.5, 1.0, 0.05, 0.25),
            SettingSpec::range("side", "Para os lados", -0.5, 0.5, 0.02, 0.0),
            SettingSpec::range("height", "Altura", -0.5, 0.5, 0.02, 0.0),
            SettingSpec::range("arm_x", "Braço: lados", -0.5, 0.5, 0.02, 0.0),
            SettingSpec::range("arm_y", "Braço: altura", -0.5, 0.5, 0.02, 0.0),
            SettingSpec::range("arm_z", "Braço: distância", -0.5, 0.5, 0.02, 0.0),
        ] {
            let _ = r.register_setting(s);
        }
    }

    fn client_setup(&self, host: &mut dyn ClientHost, _: &mut ClientSetupEvent) {
        let map = host
            .item_ids()
            .into_iter()
            .filter_map(|id| {
                let name = id.to_string();
                let kind = kind_of(name.rsplit(':').next().unwrap_or(""));
                Some((host.item_key(&id)?, kind))
            })
            .collect();
        let _ = self.kinds.set(map);
        let arm = |l| host.bake_layer(l);
        let _ = self.arms.set([arm("minecraft:player#main"), arm("minecraft:player_slim#main")]);
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        if !host.setting_bool("enabled").unwrap_or(true) {
            return Flow::Continue;
        }
        let num = |k, d: f64| host.setting_f64(k).unwrap_or(d) as f32;
        let main = matches!(event.render.hand, Hand::Main);
        let right = main != host.gui_options().main_hand_left;
        let sign = if right { 1.0 } else { -1.0 };
        let stack = event.render.stack;
        // mão secundária vazia: nada para desenhar
        if stack.is_none() && !main {
            return Flow::Continue;
        }
        let kind = stack
            .and_then(|s| self.kinds.get()?.get(&s.item()).copied())
            .unwrap_or(Kind::Other);
        let (mut at, mut ar) = if host.setting_bool("animations").unwrap_or(true) {
            animation(kind, event.render.swing)
        } else {
            ([0.0; 3], [0.0; 3])
        };
        at[0] *= sign;
        ar[1] *= sign;
        ar[2] *= sign;

        let size = num("size", 0.65);
        let pivot = [0.56 * sign, -0.52, -0.72];
        let off = [num("side", 0.0) * sign, num("height", 0.0), -num("forward", 0.25)];
        // gira e encolhe em volta da mão, não da câmera
        let moved = rotate(pivot.map(|v| v * size), ar);
        let t: [f32; 3] = std::array::from_fn(|i| pivot[i] + off[i] + at[i] - moved[i]);
        event.render.translation = t;
        event.render.rotation = ar;
        event.render.scale = size;

        // braço segurando o item (a mão vazia já usa o braço do jogo)
        if stack.is_some() && host.setting_bool("arm").unwrap_or(true) {
            if let (Some((sprite, slim)), Some(arms)) = (host.local_player_arm_skin(), self.arms.get()) {
                let name = if right { "right_arm" } else { "left_arm" };
                let found = arms[slim as usize]
                    .as_ref()
                    .and_then(|root| root.children().find(|(n, _)| *n == name));
                if let Some((_, part)) = found {
                    let mut part = part.clone();
                    part.set_pos(0.0, 0.0, 0.0);
                    part.set_rotation(0.0, 0.0, 0.0);
                    // a mão acompanha o punho do item, o golpe e a troca de item do jogo
                    let sw = event.render.swing.clamp(0.0, 1.0);
                    let q = (sw.sqrt() * std::f32::consts::PI).sin();
                    let hold = rotate(
                        [
                            (0.07 - 0.4 * q) * sign,
                            -0.08 + 0.2 * (sw.sqrt() * std::f32::consts::TAU).sin()
                                - 0.6 * event.render.equip,
                            -0.03 - 0.2 * (sw * std::f32::consts::PI).sin(),
                        ]
                        .map(|v| v * size),
                        ar,
                    );
                    let draw = &mut event.draw;
                    draw.push();
                    draw.translate(std::array::from_fn(|i| {
                        pivot[i] + off[i] + at[i]
                            + [num("arm_x", 0.0) * sign, num("arm_y", 0.0), -num("arm_z", 0.0)][i]
                            + hold[i]
                    }));
                    let o = [0.0; 3];
                    draw.rotate_about([1.0, 0.0, 0.0], ar[0], o);
                    // o braço sai do canto da tela e aponta para o item
                    draw.rotate_about([0.0, 1.0, 0.0], ar[1] + 20.0 * sign, o);
                    draw.rotate_about([0.0, 0.0, 1.0], ar[2] + 15.0 * sign, o);
                    draw.rotate_about([1.0, 0.0, 0.0], -75.0, o);
                    draw.scale([size; 3]);
                    // a ponta da mão (10 px abaixo do ombro) fica no item
                    draw.translate([0.0, -10.0 / 16.0, 0.0]);
                    draw.model_part(&part, sprite, 0xFFFFFF);
                    draw.pop();
                }
            }
        }
        Flow::Continue
    }
}

