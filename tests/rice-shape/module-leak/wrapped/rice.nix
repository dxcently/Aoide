# Every value under lib.mkDefault; a package reference inside a list is never
# forced, so the stub package set is enough.
{
  system = {
    providers.greeter = "strillix";
    module = { lib, pkgs, ... }: {
      config = lib.mkDefault {
        strillix.theme.polarity = "dark";
        environment.systemPackages = [ pkgs.jq ];
      };
    };
  };
}
