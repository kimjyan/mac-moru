APP := dist/Moru.app
CONTENTS := $(APP)/Contents

.PHONY: app
app:
	MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --locked --release --target-dir target -p moru
	mkdir -p "$(CONTENTS)/MacOS" "$(CONTENTS)/Resources"
	install -m 755 target/release/moru "$(CONTENTS)/MacOS/moru"
	install -m 644 packaging/Moru.icns "$(CONTENTS)/Resources/Moru.icns"
	install -m 644 packaging/Info.plist "$(CONTENTS)/Info.plist"
	for locale in ko en; do \
		mkdir -p "$(CONTENTS)/Resources/$$locale.lproj" && \
		install -m 644 "packaging/$$locale.lproj/InfoPlist.strings" "$(CONTENTS)/Resources/$$locale.lproj/" || exit 1; \
	done
	codesign --force --sign - "$(APP)"
