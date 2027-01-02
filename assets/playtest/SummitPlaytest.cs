using Celeste;
using Celeste.Mod;
using Monocle;

/// Lives in the mod Summit makes for tests. Built by scripts/playtest-mod.sh.
public class SummitPlaytest : EverestModule {
    private const string TestedMaps = "SummitPlaytest/";
    private const int AfterResume = 2;

    public override void Load() {
        Everest.Events.Level.OnCreatePauseMenuButtons += AddButton;
    }

    public override void Unload() {
        Everest.Events.Level.OnCreatePauseMenuButtons -= AddButton;
    }

    private static void AddButton(Level level, TextMenu menu, bool minimal) {
        if (!level.Session.Area.GetSID().StartsWith(TestedMaps))
            return;

        TextMenu.Button back = new(Dialog.Clean("SUMMIT_BACK"));
        back.Pressed(() => Engine.Instance.Exit());
        menu.Insert(AfterResume, back);
    }
}
