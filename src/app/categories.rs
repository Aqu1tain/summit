//! What objects are for, to find them without knowing what the game calls them.

use crate::language::t;
use crate::map::items::Layer;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Start,
    Text,
    Hazards,
    Platforms,
    Movement,
    Items,
    Doors,
    Camera,
    Sound,
    Look,
    Logic,
    Other,
}

/// Parts of names, the first line with one of them wins.
const WORDS: [(Category, &str); 13] = [
    (Category::Look, "gondola picoconsole introcar bridgefixed seekerstatue floatingdebris"),
    (Category::Platforms, "jumpthru dashblock crushblock kevinblock roundkevin invisiblebarrier introcrusher \
        clutterblock redblocks greenblocks yellowblocks lightningblock"),
    (Category::Doors, "oshirodoor colorswitch birdforsakencitygem"),
    (Category::Movement, "flingbird badelineboost"),
    (Category::Text, "dialog textbox cutscene npc memorial message talk tutorial credits postcard payphone \
        oshirotrigger kevins_pc wavedashmachine lorenote"),
    (Category::Camera, "camera lookout towerviewer binoculars watchtower"),
    (Category::Sound, "music ambience sound audio rumbletrigger"),
    (Category::Start, "playerspawn spawnpoint changerespawn respawntarget spawnfacing checkpoint"),
    (Category::Hazards, "spike spinner seeker fireball iceball firebarrier lightning lava blade sawblade dust \
        bumper chaser finalboss killbox killzone laser turret snowball missile eyebomb puffer brambles electric \
        poison templeeye templebigeyeball slider poisongas"),
    (Category::Look, "decal light lamp lantern torch bonfire flagline cliffflag cliffside clothesline wire cobweb \
        waterfall debris bloom colorgrade background styleground stylemask snow lens glitch hahaha billboard plateau \
        mirror resortroof mooncreature bird statue tentacles parallax shader glow sprite fog darkness hair petals \
        powersource summitcloud cabinet pedestal weather blackhole ghost rainbow displacement silhouette reskintrigger"),
    (Category::Doors, "door gate lockblock switch key button lever exitblock coverup fakewall"),
    (Category::Items, "berry cassettetape heart gem refill collect crystal infinitestar feather glider jelly \
        holdable item potion"),
    (Category::Movement, "spring booster boost bubbl cloud dream wind water iceblock conveyor zipline dash jump \
        gravity speed portal teleport warp grapple elytra"),
];

/// Names that say something else than what they are.
const NAMES: [(Category, &str); 5] = [
    (Category::Hazards, "friendlyghost"),
    (Category::Movement, "bigspinner"),
    (Category::Movement, "infinitestar"),
    (Category::Movement, "refill"),
    (Category::Items, "cassette"),
];

/// What is left, once all of the above had a say.
const LAST: [(Category, &str); 2] = [
    (Category::Platforms, "block platform cassette bridge zipmover wall floor crumble trapdoor elevator solid \
        falling panel tile"),
    (Category::Logic, "flag controller event session counter variant inventory lua toggle condition activator timer \
        detach sequencer mover batcher skinswap"),
];

impl Category {
    /// What makes a room first, then what goes around.
    pub const ALL: [Self; 12] = [
        Self::Platforms,
        Self::Hazards,
        Self::Movement,
        Self::Items,
        Self::Doors,
        Self::Start,
        Self::Camera,
        Self::Text,
        Self::Look,
        Self::Sound,
        Self::Logic,
        Self::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Start => t("Start"),
            Self::Text => t("Text"),
            Self::Hazards => t("Hazards"),
            Self::Platforms => t("Platforms"),
            Self::Movement => t("Movement"),
            Self::Items => t("Items"),
            Self::Doors => t("Doors"),
            Self::Camera => t("Camera"),
            Self::Sound => t("Sound"),
            Self::Look => t("Look"),
            Self::Logic => t("Logic"),
            Self::Other => t("Other"),
        }
    }

    /// By what the game and plugins call an object.
    pub fn of(layer: Layer, id: &str) -> Self {
        let id = id.rsplit('/').next().unwrap_or(id).to_lowercase();
        if id == "player" {
            return Self::Start;
        }
        if let Some((category, _)) = NAMES.iter().find(|(_, name)| *name == id) {
            return *category;
        }
        let has = |words: &str| words.split_whitespace().any(|word| id.contains(word));
        let found = WORDS.iter().chain(&LAST).find(|(_, words)| has(words));
        match (found, layer) {
            (Some((category, _)), _) => *category,
            (None, Layer::Triggers) => Self::Logic,
            (None, _) => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_of_the_game_are_where_one_looks() {
        for (category, ids) in [
            (Category::Start, "player checkpoint changeRespawnTrigger summitcheckpoint"),
            (Category::Text, "minitextboxTrigger everest/dialogTrigger everest/npc everest/memorial"),
            (Category::Hazards, "spikesUp spinner lightning slider seeker fireBall risingLava finalBoss friendlyGhost"),
            (Category::Platforms, "jumpThru dashBlock crushBlock zipMover fallingBlock cassetteBlock invisibleBarrier"),
            (Category::Movement, "bigSpinner refill infiniteStar spring booster dreamBlock flingBird windTrigger badelineBoost water"),
            (Category::Items, "cassette strawberry glider theoCrystal blackGem"),
            (Category::Doors, "switchGate touchSwitch key lockBlock colorSwitch oshirodoor"),
            (Category::Camera, "cameraTargetTrigger towerviewer"),
            (Category::Sound, "musicTrigger soundSource"),
            (Category::Look, "torch introCar flutterbird bloomFadeTrigger wire"),
            (Category::Logic, "everest/flagTrigger eventTrigger"),
        ] {
            for id in ids.split_whitespace() {
                assert_eq!(Category::of(Layer::Entities, id), category, "{id}");
            }
        }
        assert_eq!(Category::of(Layer::Triggers, "mod/strange"), Category::Logic);
        assert_eq!(Category::of(Layer::Entities, "mod/strange"), Category::Other);
    }
}
