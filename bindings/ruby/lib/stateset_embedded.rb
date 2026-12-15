# frozen_string_literal: true

begin
  require_relative 'stateset_embedded/stateset_embedded'
rescue LoadError
  require 'stateset_embedded/stateset_embedded'
end

module StateSet
  VERSION = '2.2.0'
end
