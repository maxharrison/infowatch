{
  description = "Pebble development shell";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      systems = [
        "aarch64-darwin"
        "x86_64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      devShells = forAllSystems (pkgs: {
        # mkShellNoCC: the stdenv's CC=clang would make the Pebble waf build fail.
        default = pkgs.mkShellNoCC (
          {
            packages = [
              # pebble-tool is not in nixpkgs, so run the pinned release with uv.
              (pkgs.writeShellScriptBin "pebble" ''
                exec ${pkgs.uv}/bin/uvx --python ${pkgs.python312}/bin/python3 \
                  --from pebble-tool==5.5.1 pebble "$@"
              '')
              # pebble-tool runs uv itself to set up the SDK.
              pkgs.uv
              pkgs.nodejs_22
              pkgs.rustup
            ];

            # pebble-sdk (Rust) runs bindgen, which needs libclang.
            LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
          }
          // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            # Link build scripts against the Nix glibc, which the Nix libclang needs.
            "CARGO_TARGET_${pkgs.stdenv.hostPlatform.rust.cargoEnvVarTarget}_LINKER" =
              "${pkgs.stdenv.cc}/bin/cc";
          }
          // pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isDarwin {
            # The SDK's macOS qemu-pebble links libpng from a Homebrew path.
            PEBBLE_QEMU_PATH = pkgs.writeShellScript "qemu-pebble" ''
              export DYLD_FALLBACK_LIBRARY_PATH="${pkgs.libpng}/lib"
              exec "$HOME/Library/Application Support/Pebble SDK/SDKs/current/toolchain/bin/qemu-pebble" "$@"
            '';
          }
        );
      });
    };
}
