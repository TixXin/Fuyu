Pod::Spec.new do |s|
  s.name           = 'FuyuDiscovery'
  s.version        = '0.1.0'
  s.summary        = 'Finds Fuyu computers on the local network'
  s.description    = 'Browses _fuyu-remote._tcp over Bonjour and reports each computer with its addresses and TXT record'
  s.license        = 'MIT'
  s.author         = 'Fuyu'
  s.homepage       = 'https://github.com/TixXin/fuyu'
  s.platforms      = { :ios => '16.4' }
  s.source         = { git: 'https://github.com/TixXin/fuyu.git' }
  s.static_framework = true
  s.dependency 'ExpoModulesCore'
  s.source_files = "**/*.{h,m,swift}"
  s.pod_target_xcconfig = {
    'DEFINES_MODULE' => 'YES',
    'SWIFT_COMPILATION_MODE' => 'wholemodule'
  }
end
