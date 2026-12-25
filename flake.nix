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
			treefmt = treefmt-nix.lib.evalModule pkgs {
				programs = {
					rustfmt.enable = true;
					prettier = {
						enable = true;
						includes = [ "*.md" ];
					};
				};
			};
		in
		{
			formatter.x86_64-linux = treefmt.config.build.wrapper;

			devShells.x86_64-linux.default = pkgs.mkShell {
				packages = [
					(pkgs.rust-bin.stable.latest.default.override {
						extensions = [
							"rust-src"
							"rust-analyzer"
						];
					})
				];
			};
		};
}
