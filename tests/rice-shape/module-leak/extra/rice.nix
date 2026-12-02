# A rice sets no Hyprland keys, whatever the priority: a base key under
# lib.mkDefault is refused too.
{
  home = {
    module = { lib, ... }: {
      config = lib.mkDefault {
        wayland.windowManager.hyprland.extraConfig = "bind = SUPER, Q, exec, foot";
      };
    };
  };
}
