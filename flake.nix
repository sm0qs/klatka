{
	description = "klatka";

	inputs = {
		nixpkgs.url = "github:nixos/nixpkgs/nixos-26.11";
		rust-overlay = {
			url = "github:oxalica/rust-overlay/master";
			inputs.nixpkgs.follows = "nixpkgs";
		};
		treefmt-nix = {
			url = "github:numtide/treefmt-nix/main";
			inputs.nixpkgs.follows = "nixpkgs";
		};
	};

	outputs =
		{
			nixpkgs,
			rust-overlay,
			treefmt-nix,
			...
		}:
		let
			pkgs = import nixpkgs {
				system = "x86_64-linux";
				overlays = [ rust-overlay.overlays.default ];
			};
			rustToolchain = pkgs.rust-bin.stable.latest.default.override {
				extensions = [
					"rust-src"
					"rust-analyzer"
				];
			};
			rustPlatform = pkgs.makeRustPlatform {
				cargo = rustToolchain;
				rustc = rustToolchain;
			};
			treefmt = treefmt-nix.lib.evalModule pkgs {
				programs = {
					rustfmt.enable = true;
					prettier = {
						enable = true;
						includes = [ "*.md" ];
					};
				};
			};
			tauriLibs = with pkgs; [
				librsvg
				webkitgtk_4_1
			];
		in
		{
			formatter.x86_64-linux = treefmt.config.build.wrapper;

			packages.x86_64-linux.default = rustPlatform.buildRustPackage (finalAttrs: {
				pname = "klatka";
				inherit ((pkgs.lib.importTOML ./src-tauri/Cargo.toml).package) version;
				src = ./.;

				cargoLock.lockFile = ./src-tauri/Cargo.lock;
				cargoRoot = "src-tauri";
				buildAndTestSubdir = finalAttrs.cargoRoot;

				pnpmDeps = pkgs.fetchPnpmDeps {
					inherit (finalAttrs) pname version src;
					fetcherVersion = 5;
					hash = "sha256-SSQdyi8uKxIeguwBDNdIxx9+wf6MOmIKuIPn4vSyR9U=";
				};

				nativeBuildInputs = with pkgs; [
					cargo-tauri.hook
					nodejs
					pnpm
					pnpmConfigHook
					pkg-config
					wrapGAppsHook4
				];
				buildInputs = tauriLibs;

				preBuild = "cargo tauri icon app-icon.svg";
			});

			devShells.x86_64-linux.default = pkgs.mkShell {
				packages = with pkgs; [
					rustToolchain
					cargo-tauri
					(writeShellScriptBin "dev" ''exec cargo tauri dev "$@"'')
					nixd
					nodejs
					pnpm
					pkg-config
					wrapGAppsHook4
				];
				buildInputs = tauriLibs;
				# Needed on Wayland to report the correct display scale
				shellHook = ''
					export XDG_DATA_DIRS="$GSETTINGS_SCHEMAS_PATH"
				'';
			};
		};
}
