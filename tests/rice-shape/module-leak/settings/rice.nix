# A rice sets no Hyprland keys, the base's settings among them.
{
  home = {
    module = { lib, ... }: {
      config = lib.mkDefault {
        wayland.windowManager.hyprland.settings.bind = [ "SUPER, Q, exec, foot" ];
      };
    };
  };
}
