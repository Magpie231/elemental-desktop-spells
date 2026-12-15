cmake_minimum_required(VERSION 3.20)
project(elemental_summon VERSION 1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(ECM 6.0 REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH})

include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)

find_package(Qt6 6.6 REQUIRED COMPONENTS Core Gui Widgets DBus)
find_package(KF6 6.0 REQUIRED COMPONENTS CoreAddons)
find_package(KWin 6.7 REQUIRED COMPONENTS kwin)
find_package(epoxy REQUIRED)

# moc has to know the plugin factory lives behind KWin's macro.
list(APPEND CMAKE_AUTOMOC_MACRO_NAMES KWIN_EFFECT_FACTORY KWIN_EFFECT_FACTORY_SUPPORTED KWIN_EFFECT_FACTORY_ENABLED KWIN_EFFECT_FACTORY_SUPPORTED_ENABLED)

add_library(elemental_summon MODULE
    src/summoneffect.cpp
    src/summoneffect.h
    src/ktx2.cpp
    src/ktx2.h
    src/main.cpp
)
qt_add_resources(elemental_summon "elemental_summon_shaders"
    PREFIX "/effects/elemental_summon"
    FILES shaders/rift_burn.frag
)
set_target_properties(elemental_summon PROPERTIES AUTOMOC ON PREFIX "")
target_link_libraries(elemental_summon PRIVATE
    Qt6::Core Qt6::Gui Qt6::DBus
    KF6::CoreAddons
    KWin::kwin
    epoxy::epoxy
)

install(TARGETS elemental_summon DESTINATION ${KDE_INSTALL_PLUGINDIR}/kwin/effects/plugins)
